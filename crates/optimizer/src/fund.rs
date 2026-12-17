//! Lockstep fill of the basket.
//!
//! The outputs are the inputs of the terminal edge. Each slice raises every
//! output that is still at the minimum pace, on that output's steepest
//! residual route. Downstream takes sum onto a shared edge, and that edge
//! takes one inverse.

use std::collections::{HashMap, HashSet};

use action::Action;
use num_bigint::BigInt;
use num_traits::{One, Zero};

use crate::solve::{self, ChordRoom};
use crate::{Edge, Flow, Plan, Problem, Route, Token};

/// One bisection step. A feasible midpoint becomes the low side.
fn shrink_bracket(lo: &BigInt, hi: &BigInt, mid_fits: bool) -> (BigInt, BigInt) {
    let mid = (lo + hi) / 2;
    if mid_fits {
        (mid, hi.clone())
    } else {
        (lo.clone(), mid)
    }
}

/// Last integer in `[lo, hi)` that `fits` accepts. The start is kept when none do.
fn search_bracket(lo: &BigInt, hi: &BigInt, mut fits: impl FnMut(&BigInt) -> bool) -> BigInt {
    let mut lo = lo.clone();
    let mut hi = hi.clone();
    while &lo + 1 < hi {
        let mid = (&lo + &hi) / 2;
        let next = shrink_bracket(&lo, &hi, fits(&mid));
        lo = next.0;
        hi = next.1;
    }
    lo
}

pub(crate) fn fund(problem: &Problem, cap: Option<&BigInt>) -> Plan {
    let ceiling = match cap {
        Some(cap) => cap.clone(),
        None => {
            let bound = solve::output_bound(problem);
            if bound.is_zero() {
                return State::open(problem).plan(problem);
            }
            bound
        }
    };
    let mut state = State::open(problem);
    while state.pace(problem) < ceiling && state.step(problem, &ceiling) {}
    state.plan(problem)
}

struct State {
    inputs: HashSet<Token>,
    budget: HashMap<Token, BigInt>,
    held: HashMap<Token, BigInt>,
    tender: Vec<BigInt>,
    route_in: Vec<BigInt>,
    route_out: Vec<BigInt>,
    opened: HashSet<Action>,
    gas: BigInt,
}

struct Choice {
    output: usize,
    route: usize,
    need: BigInt,
}

struct Quote {
    takes: HashMap<usize, BigInt>,
    order: Vec<usize>,
    spend: HashMap<Token, BigInt>,
    sink_out: HashMap<usize, BigInt>,
    gas: BigInt,
}

struct Rank {
    route: usize,
    source_in: BigInt,
    slope_num: BigInt,
    slope_den: BigInt,
    budget: BigInt,
    hub: bool,
}

impl State {
    fn open(problem: &Problem) -> Self {
        Self {
            inputs: problem.inputs.iter().map(|input| input.token).collect(),
            budget: problem
                .inputs
                .iter()
                .map(|input| (input.token, input.amount.clone()))
                .collect(),
            held: HashMap::new(),
            tender: vec![BigInt::from(0); problem.edges.len()],
            route_in: vec![BigInt::from(0); problem.routes.len()],
            route_out: vec![BigInt::from(0); problem.routes.len()],
            opened: HashSet::new(),
            gas: BigInt::from(0),
        }
    }

    fn pace(&self, problem: &Problem) -> BigInt {
        problem
            .outputs
            .iter()
            .map(|output| {
                self.held
                    .get(&output.token)
                    .cloned()
                    .unwrap_or_else(BigInt::zero)
                    / &output.weight
            })
            .min()
            .unwrap_or_else(BigInt::zero)
    }

    fn step(&mut self, problem: &Problem, ceiling: &BigInt) -> bool {
        let pace = self.pace(problem);
        let needs = self.unit_needs(problem, &pace);
        if needs.is_empty() {
            return false;
        }
        let mut banned: HashMap<usize, HashSet<usize>> = HashMap::new();
        loop {
            let Some(choices) = self.select(problem, &needs, &banned) else {
                return false;
            };
            let hi = self.slice_hi(problem, ceiling, &pace);
            if hi >= BigInt::one() {
                if let Some(quote) = self.largest(problem, &choices, &pace, &hi) {
                    self.apply(problem, &quote);
                    return true;
                }
            }
            if let Some(quote) = self.micro(problem, &choices) {
                self.apply(problem, &quote);
                return true;
            }
            let mut banned_one = false;
            for choice in &choices {
                if self.max_need(problem, choice.route, &choice.need).is_none() {
                    banned
                        .entry(choice.output)
                        .or_default()
                        .insert(choice.route);
                    banned_one = true;
                }
            }
            if !banned_one {
                return false;
            }
        }
    }

    fn unit_needs(&self, problem: &Problem, pace: &BigInt) -> Vec<(usize, BigInt)> {
        let mut needs = Vec::new();
        for (index, output) in problem.outputs.iter().enumerate() {
            let held = self
                .held
                .get(&output.token)
                .cloned()
                .unwrap_or_else(BigInt::zero);
            if &held / &output.weight != *pace {
                continue;
            }
            let need = (pace + 1) * &output.weight - &held;
            if need > BigInt::zero() {
                needs.push((index, need));
            }
        }
        needs
    }

    fn slice_hi(&self, problem: &Problem, ceiling: &BigInt, pace: &BigInt) -> BigInt {
        let mut hi = ceiling - pace;
        for output in &problem.outputs {
            let held = self
                .held
                .get(&output.token)
                .cloned()
                .unwrap_or_else(BigInt::zero);
            let floor = &held / &output.weight;
            if floor > *pace {
                let gap = floor - pace;
                if gap < hi {
                    hi = gap;
                }
            }
        }
        hi
    }

    fn select(
        &self,
        problem: &Problem,
        needs: &[(usize, BigInt)],
        banned: &HashMap<usize, HashSet<usize>>,
    ) -> Option<Vec<Choice>> {
        let mut choices = Vec::with_capacity(needs.len());
        for (output, need) in needs {
            let route = self.best_route(problem, *output, banned.get(output))?;
            choices.push(Choice {
                output: *output,
                route,
                need: need.clone(),
            });
        }
        Some(choices)
    }

    fn best_route(
        &self,
        problem: &Problem,
        output: usize,
        banned: Option<&HashSet<usize>>,
    ) -> Option<usize> {
        let token = problem.outputs[output].token;
        let mut best: Option<Rank> = None;
        for (index, route) in problem.routes.iter().enumerate() {
            if banned.is_some_and(|banned| banned.contains(&index)) {
                continue;
            }
            if sink_token(problem, route) != Some(token) {
                continue;
            }
            let Some(rank) = self.rank(problem, index) else {
                continue;
            };
            if best.as_ref().is_none_or(|current| better(&rank, current)) {
                best = Some(rank);
            }
        }
        best.map(|rank| rank.route)
    }

    fn rank(&self, problem: &Problem, route: usize) -> Option<Rank> {
        let quote = self.piece(problem, route)?;
        let sink_out = quote.sink_out.get(&route)?.clone();
        if sink_out.is_zero() {
            return None;
        }
        let source_in = quote
            .spend
            .values()
            .fold(BigInt::zero(), |sum, spend| sum + spend);
        let slope_den = if source_in.is_zero() {
            BigInt::one()
        } else {
            source_in.clone()
        };
        Some(Rank {
            route,
            source_in,
            slope_num: sink_out,
            slope_den,
            budget: self.route_budget(problem, route),
            hub: touches_hub(problem, route),
        })
    }

    /// Largest sink this route can pay while every take stays on its open chord.
    fn piece(&self, problem: &Problem, route: usize) -> Option<Quote> {
        let one = BigInt::one();
        self.price(problem, &[(route, one.clone())], true)?;
        let mut proven = one;
        let mut fail: BigInt = &proven * 2;
        while self
            .price(problem, &[(route, fail.clone())], true)
            .is_some()
        {
            proven = fail.clone();
            fail = &proven * 2;
        }
        let proven = search_bracket(&proven, &fail, |mid| {
            self.price(problem, &[(route, mid.clone())], true).is_some()
        });
        self.price(problem, &[(route, proven)], true)
    }

    fn route_budget(&self, problem: &Problem, route: usize) -> BigInt {
        let Some(token) = source_token(problem, &problem.routes[route]) else {
            return BigInt::zero();
        };
        self.budget
            .get(&token)
            .cloned()
            .unwrap_or_else(BigInt::zero)
    }

    fn largest(
        &self,
        problem: &Problem,
        choices: &[Choice],
        pace: &BigInt,
        hi: &BigInt,
    ) -> Option<Quote> {
        let lo = search_bracket(&BigInt::zero(), &(hi + 1), |mid| {
            let demands = self.demands_at(problem, choices, pace, mid);
            self.price(problem, &demands, true).is_some()
        });
        if lo.is_zero() {
            return None;
        }
        let demands = self.demands_at(problem, choices, pace, &lo);
        self.price(problem, &demands, true)
    }

    fn demands_at(
        &self,
        problem: &Problem,
        choices: &[Choice],
        pace: &BigInt,
        delta: &BigInt,
    ) -> Vec<(usize, BigInt)> {
        choices
            .iter()
            .map(|choice| {
                let output = &problem.outputs[choice.output];
                let held = self
                    .held
                    .get(&output.token)
                    .cloned()
                    .unwrap_or_else(BigInt::zero);
                let need = (pace + delta) * &output.weight - held;
                (choice.route, need)
            })
            .collect()
    }

    fn micro(&self, problem: &Problem, choices: &[Choice]) -> Option<Quote> {
        let width = choices
            .iter()
            .map(|choice| choice.need.clone())
            .max()
            .unwrap_or_else(BigInt::zero);
        if width <= BigInt::one() {
            return None;
        }
        let lo = search_bracket(&BigInt::zero(), &width, |mid| {
            let demands: Vec<(usize, BigInt)> = choices
                .iter()
                .map(|choice| {
                    let need: BigInt = &choice.need * mid / &width;
                    (choice.route, need)
                })
                .filter(|(_, need)| !need.is_zero())
                .collect();
            demands.len() == choices.len() && self.price(problem, &demands, true).is_some()
        });
        if lo.is_zero() {
            return None;
        }
        let demands: Vec<(usize, BigInt)> = choices
            .iter()
            .map(|choice| {
                let need: BigInt = &choice.need * &lo / &width;
                (choice.route, need)
            })
            .filter(|(_, need)| !need.is_zero())
            .collect();
        self.price(problem, &demands, true)
    }

    fn max_need(&self, problem: &Problem, route: usize, need: &BigInt) -> Option<Quote> {
        if need.is_zero() {
            return None;
        }
        if let Some(quote) = self.price(problem, &[(route, need.clone())], true) {
            return Some(quote);
        }
        let lo = search_bracket(&BigInt::zero(), need, |mid| {
            self.price(problem, &[(route, mid.clone())], true).is_some()
        });
        if lo.is_zero() {
            return None;
        }
        self.price(problem, &[(route, lo)], true)
    }

    fn price(
        &self,
        problem: &Problem,
        demands: &[(usize, BigInt)],
        chord_cap: bool,
    ) -> Option<Quote> {
        let demands: Vec<(usize, BigInt)> = demands
            .iter()
            .filter(|(_, need)| !need.is_zero())
            .cloned()
            .collect();
        if demands.is_empty() {
            return None;
        }
        let mut successors: HashMap<usize, HashSet<usize>> = HashMap::new();
        let mut predecessor: HashMap<usize, usize> = HashMap::new();
        let mut need: HashMap<usize, BigInt> = HashMap::new();
        for (route_index, sink_need) in &demands {
            let route = problem.routes.get(*route_index)?;
            let last = *route.edges.last()?;
            *need.entry(last).or_default() += sink_need;
            for pair in route.edges.windows(2) {
                successors.entry(pair[0]).or_default().insert(pair[1]);
                predecessor.insert(pair[1], pair[0]);
            }
        }
        let mut pending: HashMap<usize, usize> = successors
            .iter()
            .map(|(edge, next)| (*edge, next.len()))
            .collect();
        let mut queue = Vec::new();
        let mut seen = HashSet::new();
        for (route_index, _) in &demands {
            let last = *problem.routes[*route_index].edges.last().unwrap();
            if seen.insert(last) && !successors.contains_key(&last) {
                queue.push(last);
            }
        }
        let mut contrib: HashMap<usize, BigInt> = HashMap::new();
        let mut held_left = self.held.clone();
        let mut takes: HashMap<usize, BigInt> = HashMap::new();
        let mut order = Vec::new();
        while let Some(edge_index) = queue.pop() {
            let required = need.get(&edge_index).cloned().unwrap_or_else(BigInt::zero);
            let take = if required.is_zero() {
                BigInt::zero()
            } else {
                let take = solve::least_take(
                    &problem.edges[edge_index],
                    &self.tender[edge_index],
                    &required,
                )?;
                if chord_cap && spills(&problem.edges[edge_index], &self.tender[edge_index], &take)
                {
                    return None;
                }
                take
            };
            takes.insert(edge_index, take.clone());
            order.push(edge_index);
            let Some(&upstream) = predecessor.get(&edge_index) else {
                continue;
            };
            *contrib.entry(upstream).or_default() += &take;
            let left = pending.get_mut(&upstream)?;
            *left -= 1;
            if *left == 0 {
                let token = token_out(&problem.edges[upstream])?;
                let sum = contrib.get(&upstream).cloned().unwrap_or_else(BigInt::zero);
                let cover = if self.inputs.contains(&token) {
                    BigInt::zero()
                } else {
                    let have = held_left.get(&token).cloned().unwrap_or_else(BigInt::zero);
                    let cover = if have < sum { have } else { sum.clone() };
                    *held_left.entry(token).or_default() -= &cover;
                    cover
                };
                need.insert(upstream, &sum - &cover);
                queue.push(upstream);
            }
        }
        if takes.values().all(Zero::is_zero) {
            return None;
        }
        let mut spend: HashMap<Token, BigInt> = HashMap::new();
        for (edge_index, take) in &takes {
            if take.is_zero() {
                continue;
            }
            let token = token_in(&problem.edges[*edge_index])?;
            if self.inputs.contains(&token) {
                *spend.entry(token).or_default() += take;
            }
        }
        for (token, spent) in &spend {
            let room = self.budget.get(token).cloned().unwrap_or_else(BigInt::zero);
            if spent > &room {
                return None;
            }
        }
        let gas = self.quote_gas(problem, &takes)?;
        let mut sink_out = HashMap::new();
        for (route_index, _) in &demands {
            let last = *problem.routes[*route_index].edges.last().unwrap();
            let take = takes.get(&last).cloned().unwrap_or_else(BigInt::zero);
            let gained = solve::produce(&problem.edges[last], &self.tender[last], &take);
            sink_out.insert(*route_index, gained);
        }
        Some(Quote {
            takes,
            order,
            spend,
            sink_out,
            gas,
        })
    }

    fn quote_gas(&self, problem: &Problem, takes: &HashMap<usize, BigInt>) -> Option<BigInt> {
        if problem.gas.is_empty() && problem.gas_ceiling.is_none() {
            return Some(BigInt::zero());
        }
        let mut opened = self.opened.clone();
        let mut gas = BigInt::zero();
        for (edge_index, take) in takes {
            if take.is_zero() {
                continue;
            }
            for (action, _) in
                solve::paid_shares(&problem.edges[*edge_index], &self.tender[*edge_index], take)
            {
                if !opened.insert(action.clone()) {
                    continue;
                }
                if let Some(cost) = problem.gas.get(&action) {
                    gas += cost;
                }
            }
        }
        if let Some(ceiling) = &problem.gas_ceiling {
            if &self.gas + &gas > *ceiling {
                return None;
            }
        }
        Some(gas)
    }

    fn apply(&mut self, problem: &Problem, quote: &Quote) {
        let gas_before = self.gas.clone();
        for edge_index in quote.order.iter().rev() {
            let take = quote
                .takes
                .get(edge_index)
                .cloned()
                .unwrap_or_else(BigInt::zero);
            if take.is_zero() {
                continue;
            }
            let edge = &problem.edges[*edge_index];
            let token_in = token_in(edge).expect("edge spends one token");
            let token_out = token_out(edge).expect("edge pays one token");
            if self.inputs.contains(&token_in) {
                let room = self.budget.get_mut(&token_in).expect("budget");
                *room -= &take;
            } else {
                let held = self.held.entry(token_in).or_default();
                *held -= &take;
            }
            let opened_at = self.tender[*edge_index].clone();
            let gained = solve::produce(edge, &opened_at, &take);
            self.tender[*edge_index] += &take;
            *self.held.entry(token_out).or_default() += &gained;
            for (action, _) in solve::paid_shares(edge, &opened_at, &take) {
                if self.opened.insert(action.clone()) {
                    if let Some(cost) = problem.gas.get(&action) {
                        self.gas += cost;
                    }
                }
            }
        }
        debug_assert_eq!(&self.gas - &gas_before, quote.gas);
        for (route_index, gained) in &quote.sink_out {
            self.route_out[*route_index] += gained;
            let first = problem.routes[*route_index].edges[0];
            let take = quote
                .takes
                .get(&first)
                .cloned()
                .unwrap_or_else(BigInt::zero);
            let owners: Vec<usize> = quote
                .sink_out
                .keys()
                .copied()
                .filter(|other| problem.routes[*other].edges[0] == first)
                .collect();
            if owners.len() <= 1 {
                self.route_in[*route_index] += &take;
            } else {
                let weight: BigInt = owners
                    .iter()
                    .map(|other| {
                        quote
                            .sink_out
                            .get(other)
                            .cloned()
                            .unwrap_or_else(BigInt::zero)
                    })
                    .fold(BigInt::zero(), |sum, gained| sum + gained);
                if weight.is_zero() {
                    continue;
                }
                self.route_in[*route_index] += &take * gained / &weight;
            }
        }
    }

    fn plan(&self, problem: &Problem) -> Plan {
        let received: Vec<(Token, BigInt)> = problem
            .outputs
            .iter()
            .map(|output| {
                (
                    output.token,
                    self.held
                        .get(&output.token)
                        .cloned()
                        .unwrap_or_else(BigInt::zero),
                )
            })
            .collect();
        let spent: Vec<(Token, BigInt)> = problem
            .inputs
            .iter()
            .map(|input| {
                let left = self
                    .budget
                    .get(&input.token)
                    .cloned()
                    .unwrap_or_else(BigInt::zero);
                (input.token, &input.amount - &left)
            })
            .collect();
        let legs: Vec<(BigInt, BigInt)> = problem
            .outputs
            .iter()
            .zip(&received)
            .map(|(output, (_, held))| (held.clone(), output.weight.clone()))
            .collect();
        let mut flows = Vec::new();
        for (index, (input, output)) in self.route_in.iter().zip(&self.route_out).enumerate() {
            if input.is_zero() && output.is_zero() {
                continue;
            }
            flows.push(Flow {
                route: index,
                input: input.clone(),
                output: output.clone(),
            });
        }
        Plan {
            count: routing::basket::basket_count(&legs).unwrap_or_else(BigInt::zero),
            flows,
            spent,
            received,
            tenders: solve::tenders(problem, &self.tender),
            gas: self.gas.clone(),
        }
    }
}

fn better(candidate: &Rank, current: &Rank) -> bool {
    let candidate_free = candidate.source_in.is_zero();
    let current_free = current.source_in.is_zero();
    match (candidate_free, current_free) {
        (true, false) => return true,
        (false, true) => return false,
        (true, true) => {}
        (false, false) => {
            let left = &candidate.slope_num * &current.slope_den;
            let right = &current.slope_num * &candidate.slope_den;
            if left != right {
                return left > right;
            }
        }
    }
    if candidate.budget != current.budget {
        return candidate.budget > current.budget;
    }
    if candidate.hub != current.hub {
        return candidate.hub;
    }
    candidate.route < current.route
}

fn spills(edge: &Edge, tender: &BigInt, take: &BigInt) -> bool {
    match solve::chord_room(edge, tender) {
        ChordRoom::Unlimited => false,
        ChordRoom::Exhausted => !take.is_zero(),
        ChordRoom::Open { rem_w } => take > &rem_w,
    }
}

fn touches_hub(problem: &Problem, route: usize) -> bool {
    let hubs: HashSet<Token> = problem.hubs.iter().copied().collect();
    problem.routes[route].edges.iter().any(|index| {
        let edge = &problem.edges[*index];
        edge.token_in().is_some_and(|token| hubs.contains(&token))
            || edge.token_out().is_some_and(|token| hubs.contains(&token))
    })
}

fn source_token(problem: &Problem, route: &Route) -> Option<Token> {
    let index = *route.edges.first()?;
    problem.edges.get(index)?.token_in()
}

fn sink_token(problem: &Problem, route: &Route) -> Option<Token> {
    let index = *route.edges.last()?;
    problem.edges.get(index)?.token_out()
}

fn token_in(edge: &Edge) -> Option<Token> {
    edge.token_in()
}

fn token_out(edge: &Edge) -> Option<Token> {
    edge.token_out()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use action::Action;

    use super::*;
    use crate::{Chord, Curve, Edge, Input, Output, Token};

    fn z(value: i64) -> BigInt {
        BigInt::from(value)
    }

    fn token(byte: u8) -> Token {
        Token([byte; 20])
    }

    fn swap(token_in: Token, token_out: Token, pool: u8) -> Action {
        let contract = action::Address::new([pool; 20]).expect("contract");
        Action::Swap(
            action::Swap::new(
                contract,
                contract.pool_id(),
                token_in,
                token_out,
                action::Invariant::Product,
            )
            .expect("swap"),
        )
    }

    /// Width 80 pays 40, and the budget pays for 20 of that output.
    fn half_slope(budget: i64) -> Problem {
        let action = swap(token(1), token(2), 1);
        Problem {
            inputs: vec![Input {
                token: token(1),
                amount: z(budget),
            }],
            outputs: vec![Output {
                token: token(2),
                weight: z(1),
            }],
            edges: vec![Edge {
                action: action.clone(),
                curve: Curve::Chords(vec![Chord {
                    width: z(80),
                    output: z(40),
                    action,
                }]),
            }],
            routes: vec![Route { edges: vec![0] }],
            hubs: Vec::new(),
            gas: BTreeMap::new(),
            gas_ceiling: None,
        }
    }

    fn sink_fits(state: &State, problem: &Problem, amount: &BigInt) -> bool {
        state.price(problem, &[(0, amount.clone())], true).is_some()
    }

    #[attest::defi_proofs(
        path = "rocq/search/Bisect.v",
        theory = ["bisection_terminal", "bisection_shrinks_the_bracket"],
        relation = "cleared",
    )]
    #[test]
    fn the_bracket_keeps_the_feasible_side_and_stops_on_the_last_fit() {
        let (low, high) = shrink_bracket(&z(0), &z(8), true);
        assert_eq!((low, high), (z(4), z(8)));
        let (low, high) = shrink_bracket(&z(0), &z(8), false);
        assert_eq!((&low, &high), (&z(0), &z(4)));
        assert!(high - low < z(8));

        let budget = z(40);
        let found = search_bracket(&z(0), &z(41), |count| count * 2 <= budget);
        assert_eq!(found, z(20));
        assert!(found.clone() * 2 <= budget);
        assert!((&found + 1) * 2 > budget);
        for count in 0..=40 {
            if z(count) * 2 <= budget {
                assert!(z(count) <= found);
            }
        }
    }

    #[attest::defi_proofs(
        path = "rocq/search/Bisect.v",
        theory = ["bisection_terminal", "bisection_shrinks_the_bracket"],
        relation = "cleared",
    )]
    #[test]
    fn piece_largest_and_max_need_stop_where_the_next_sink_fails() {
        let problem = half_slope(40);
        let state = State::open(&problem);
        let piece = state.piece(&problem, 0).expect("piece");
        let piece_sink = piece.sink_out.get(&0).expect("sink").clone();
        assert!(sink_fits(&state, &problem, &piece_sink));
        assert!(!sink_fits(&state, &problem, &(&piece_sink + 1)));

        let choices = vec![Choice {
            output: 0,
            route: 0,
            need: z(1),
        }];
        let largest = state
            .largest(&problem, &choices, &z(0), &z(30))
            .expect("largest");
        let largest_sink = largest.sink_out.get(&0).expect("sink").clone();
        assert_eq!(largest_sink, z(20));
        assert!(sink_fits(&state, &problem, &largest_sink));
        assert!(!sink_fits(&state, &problem, &(&largest_sink + 1)));

        let capped = state.max_need(&problem, 0, &z(40)).expect("max need");
        let capped_sink = capped.sink_out.get(&0).expect("sink").clone();
        assert_eq!(capped_sink, piece_sink);
        assert!(!sink_fits(&state, &problem, &(&capped_sink + 1)));
    }
}

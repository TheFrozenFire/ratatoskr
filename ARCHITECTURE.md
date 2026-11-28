# Architecture

Ratatoskr finds mainnet pools, reads the on-chain fields those pools use to quote, and stores a price curve for each one. The stored history is the header chain, the era1 receipt bytes of a pre-merge bloom hit, and the receipt bundle of a post-merge bloom hit. The stored pool data is the quote inputs and the price curve.

The entity flow is discovery, then a detail read, then the tick book where a pool has one, then fit. The joined inputs a local quote reads are the quote inputs: the configuration, the quoting state, and the tick book.

## Pipelines

Three pipelines run in one process. A bare `ratatoskr` starts the database service, the peer service, and all three: header sync, discovery, and the state pipeline. `--pipeline` selects a subset. The state pipeline is a separate task from `RunPhase::All`.

**Header sync** appends the header chain from peers: hash, parent, timestamp, receipts root, and logs bloom. It awaits `Sink::push`. The cursor advances when the sink returns `Applied`. A rejected push retries the same cursor. The cursor stays 32 blocks behind the highest block a connected peer has advertised. That advertisement starts at the handshake and rises when the peer announces a block or a block range. When the announcement is quiet, header sync reads the block 32 ahead of the cursor, and a header there makes the cursor safe to store.

**Discovery** writes pool identities. `corpus/mainnet.yaml` is the seed file: the wrapper and each enumeration root. Ingest probes a list root for the view that answers, asks the Curve address provider for registries, and searches for the first block that holds a log root's code. Those reads land in the venue catalog as discovery notes. The token lens then reads `symbol()` and `decimals()` for the wrapper and for every token a pool names, and writes them on the token record. A factory that keeps a list is read by the index lens. A factory whose pools are named by a creation event is found by a bloom hit, then by that event in the receipt bundle. A registry covers Curve pools whose identity comes from the registry. The receipt corpus can contribute creation events it already holds. A pool identity is a factory pool, a singleton pool, or a registry pool. A settlement records fills. When the pass finishes, discovery waits and reads lists, blooms, and token details again as the header cursor advances. The corpus fold does not repeat in that process.

Discovery commits through the store. List cursors and bloom cursors move inside `commit_chunk`.

History for a bloom hit comes from an era1 file before the merge and from a peer after it. Pre-merge receipt bytes for that hit stay in the discovery store. A post-merge bloom hit reads its receipt bundle from the corpus when the bundle is already stored, and otherwise from a peer, then stores that bundle in the corpus. The creation events become pool identities in the same pass. An unserved span leaves the cursor on the last committed block. The stored history for a block is its header and, for a post-merge bloom hit, its receipt bundle.

**State pipeline** runs on identities discovery has already written. For each pool it stores configuration, quoting state, the tick book, and a price curve, then a pair conduit for each ordered pair those curves price. Each pass reads quoting state at the latest stored header. `--pin-block` holds that read at one block. The work queue leases one stage at a time. The stages are configuration, quoting state, tick book, fit, and the pair conduit. With no `--data-dir` it opens the live catalog. `--copy-from` copies a stratified identity sample into `--data-dir` first.

**Oracle pipeline** is not one of those three. `--pipeline oracles` fetches the Ethereum mainnet feed directory at `https://reference-data-directory.vercel.app/feeds-mainnet.json` and writes `feeds.redb`. Decimals, description, and version are written once. A later read that disagrees is a mismatch and the stored values stay. A new chain phase appends, and that write inserts one history job for the phase. The job is not claimed. Answers come from `AnswerUpdated` logs on the phase's aggregator. The round id in the log is the aggregator's round. A zero value is not stored. The first pass reads the last 8,000 blocks, then walks further back only for a feed that still has no answer, as far as that feed's heartbeat. The follow cursor then moves forward with new blocks. `AggregatorConfirmed` on the proxy reads configuration again. The pipeline does not open the venue catalog.

**Spot pipeline** is not one of those three. `--pipeline spots` reads stored pair conduits from the open venue catalog and writes `spots.redb`. A spot is the price of selling the token into wrapped ETH or USDC. The price is the opening slope of the pool that pays the most on that first piece, in raw units. The other direction is stored beside it, inverted into the same units. The listener derives their ratio and does not average them. The direct conduit is the reference. One hub is used only when that conduit is absent, and only when both directions of both legs agree within a factor of two. The closest agreement wins. A path through two hubs is not a spot. Each pass replaces the table, so a token that lost its price is dropped. Native ETH copies the wrapped ETH price. ETH in wrapped ETH is one for one. The pass waits 60 seconds and reads again. It does not open `feeds.redb` and it does not read an answer. The process serves that table on `process.jsonrpc`, `127.0.0.1:9738` by default. `spot` reads one token in one numeraire. `spots` reads a page or every numeraire of one token. `spots_count` is the row count. A row is the sale slope, the other direction when it exists, their ratio, the conduit count, and the earliest block on the sale. The listener reads the spot file this process already has open. A row from an older shape is skipped until the next pass replaces it.

## Detail read

The detail lens reads a batch of pools in one call. That call returns the configuration and the quoting state. Tick words are read later into the tick book.

**Configuration** is written once. It holds the pool's tokens, and the facts that identify how the pool is built: the home contract, a hook, tick spacing, and a concentrated pool's fee. A later read that disagrees is a mismatch. The stored configuration stays.

**Quoting state** is the block-pinned record of the values that change. It holds reserves, a constant-product pool's fee, price, in-range liquidity, the tick bitmap, protocol fee, balances, weights, amplification, rates, price scales, and a Metric pool's bins. Each successful write is a new generation.

The tick bitmap is part of the quoting state. It names which ticks are initialized. The liquidity at those ticks is the tick book.

An unpriced quoting state stays in the catalog on the quoting-state stage. A truncated book, whose tick bitmap was cut off, stays on the quoting-state stage until a later read returns the rest. A failed read records the pool.

## Tick book

The tick lens reads tick words for ticks the bitmap has named. The tick book is those words, stored for one generation. A page is one stored slice of the book.

A concentrated pool with initialized ticks needs its tick book before fit, because the ladder and the sampling ceiling depend on the tick words. A pool with an empty tick bitmap goes from quoting state to fit.

A head-class refresh with an unchanged bitmap keeps the tick pages and marks them with the new generation. Any other new quoting state replaces the tick book.

## Fit

Fit stores the price curve for one generation. A local quote is computed from the quote inputs. Selection may score formulas against a grid of those local quotes. The stored price curve is the formula selection keeps, or a skipped curve.

Fit reads local quotes of the quote inputs. The live stages are configuration, quoting state, the tick book, fit, and the pair conduit. `venue::pause_work` in `crates/venue/src/lib.rs` stops those stages from claiming more work, and header and discovery reads wait with them. Peer sessions stay connected. `venue::resume_work` lets the same stages claim again. SIGUSR1 pauses and SIGUSR2 resumes. The status view's `p` key sends `POST /pause` or `POST /resume` to the exporter in that same process. A new quoting state drops the price curve.

An estimate is read from the stored price curve. A local quote is read from the quote inputs.

## Pair conduit

A pair conduit is the quote of every direct swap that spends one token and pays another. At input `x` its value is the most those swaps can pay together:

```
F(x) = max { sum f_i(x_i) | x_i >= 0, sum x_i <= x }
```

Each swap is one direction of one pool. The stored row is the slope merge of those swaps: the next input goes to the swap whose marginal is currently highest. The two directions of one pool are members of opposite conduits. A path through a third token is a composition of pair conduits.

## Action

`crates/action` names one synchronous token transform. `action::Action` is that closed set: a custodial wrap, an exchange-rate wrap, a swap, a fungible liquidity mint or burn, a vault deposit or redeem, a rebasing supply or withdraw, a synchronous stake or unstake, a peg convert or a migration, an order fill, and a split or merge of principal and yield. Amounts, fees, and reserves are not fields. A factory pool stores its address in the low 20 bytes of the pool id. A singleton pool stores the 32-byte id.

A pair conduit still stores only the swaps between two tokens. A mint, a vault deposit, and a fill are actions the conduit stage does not store. The pool key on a slope segment stays `routing::Action` in `crates/routing/src/lib.rs`. This crate does not read the catalog.

A concentrated-liquidity position is an NFT and stays out of the set. A transfer, an approval, a bridge, a queued withdrawal, a flash loan, a zap, a borrow, and a donation stay out.

## Hub label

A hub label is the directed quote from a token to one hub. The opposite direction is a different label. When both labels name the same hub, the candidate is `hop_num / hop_den` in `crates/routing/src/hub.rs`. When the labels name different hubs, the candidate inserts the quote from the first hub to the second, `two_hub_num / two_hub_den`. The direct quote stays in the candidate set. Each candidate enters as its numerator times the other quote's denominator, and the choice is the maximum of those keys. Which hub wins can change with the input. A quote through a token that is not one of those hubs can beat both the direct quote and the hub quote.

The stage runs after fit. A curve write queues the ordered pairs of its priced directions. The first pass of a state run also queues pairs whose stored conduit is missing or behind the curves already in the catalog. The merge reads slope segments from `estimate` at the origin, the sampling ceiling, and the grid fractions of that ceiling. It does not hold a curve lease while it merges.

## Searcher

`crates/searcher` builds a route set from a trade. The trade names input tokens with amounts and the output tokens. The query adds the hub list, the wrapped token, and the bounds of the endpoint walk. Execution asks the caller for each pair conduit it needs. The routes are the direct curve, a path through one hub, a path through two hubs, and a bounded walk from an endpoint that names at most 64 conduits, to a depth of 8 conduits. The walk keeps a hub-free path and joins a tendril into a hub with a tendril leaving a hub. A token wider than that bound is probed for a conduit to the other endpoint and for a conduit to each hub, and it is not expanded. A curve is stored once, and the slope segments keep the pool each piece spends. Native ETH is the zero address. The wrap to the wrapped token pays one wrapped token per native token at any size, and the reverse pays one native token per wrapped token. The catalog read stays `Catalog::read_conduit` and `Catalog::visit_conduits` in `crates/venue/src/conduit.rs`. The search returns the curves. The searcher does not allocate the flow. `crates/survey` opens the entity catalog, reads the wrapped token and token symbols from the token records, ranks hubs by how many conduits name each token, and runs that search on the highest 32. Trades are chosen from that ranking. `bins/seek` is that command. The trades cover each venue kind, native ETH and the wrapped token, the hub pairs, one-hub leaf pairs, and token pairs whose shortest conduit path is longer than two hubs.

## Trade

`crates/trade` is the trade a caller stands behind. It names input tokens with amounts, output tokens with weights, the wrapped token when an input is native ETH, and an optional gas ceiling. It builds the search and hands each pair conduit to the allocator as one edge. The chords stay in the stored merge, and each chord names the action that receives that input. A custodial wrap is one unlimited edge, built from native ETH on one side of the wrap curve. The caller names each pool key as an `action::Action`. The crate does not read a venue kind and does not open the catalog.

## Optimizer

`crates/optimizer` allocates across pair conduits. Each edge is one pair conduit or one custodial wrap. A conduit's chords stay in the stored merge, and each chord names the action that receives that input. A custodial wrap has no chords and pays one token out for one token in. The allocator bisects the basket count. A fill of one output that runs out of routes is the largest count. A count asks each output for that count times its weight. The fill walks the routes from the outputs toward the inputs and books one net input on each shared edge. The output of an edge is `routing::quote` of that net. The next piece is the longest source that still sits on the current slope segment of every edge. That span is kept when its sink output per input beats the whole budget, and the longer prefix wins a tie. A path is the composed quote. An intermediate balance above an output's demand is spent before new source input. Equal rates keep a hub, then the larger delivery, then the earlier route. The objective is the basket count. Gas is that action's units the first time one of its chords receives input. A gas ceiling drops a candidate that would pass it. The allocator does not read a venue kind. The catalog read stays in `venue`.

## Simulation

`crates/simulate` marks a finished plan in one numeraire. The price of a token is the first slope segment of its pair conduit into the wrapped token, in the two tokens' raw units. When that conduit is absent, the price is the product of the first slope into one hub and the first slope from that hub into the wrapped token. Native ETH takes the wrap's one-for-one rate. The score is the numeraire value of the input, the numeraire value of the output, and the gas the plan opened. The gap is the input value minus the output value. The searcher and the optimizer quote in the tokens' own units. The prices are applied after the plan exists.

`survey` is the command. It opens `entities.redb` read-only in single-writer mode and follows the writer's commits. Discovery and the work queue stay closed. It prepares the same trades as `seek`, allocates each one, and prints the score. A pool that the plan spends in two directions is counted on the score. Each direction is still quoted from that direction's own curve.

## Basket

A basket asks for output tokens in fixed weights. Holding `h` supports count `q` at weight `r` when `q * r <= h`. For a positive weight the last count is the floor quotient `h / r`. The basket count is the minimum of those last counts. Opening a pool is worth the baskets it adds, minus the cost of opening it.

## Depletion

Depletion is the reserve a quote uses. A pool named by more than one pair conduit shares one ledger. The trading set keeps one tender per direction and quotes it from the original reserves: `kept / denominator` of the tender enters the reserve, and same-direction tenders are one submission. The accrued-fee update deposits the whole tender and quotes the next piece against the new reserve. That update is not the ledger. Two directions of one multi-coin pool leave different reserves when their order is swapped.

On two roads that carry a demand of 2, one latency equals its flow and the other latency is the constant 2. The cost is 3 only when the flow on the linear road is 1. That split equalizes the linear road's marginal social cost with the constant latency. A cross link of latency 0 raises the even split from 3 to 4.

## Refresh

The watch reads receipt logs the peer service already holds and marks a pool dirty when a log is newer than its quoting state. Dirty work is claimed ahead of a quiet pool.

A swap or a sync is a head class: reserves or price moved. A mint or a burn is a tick class: liquidity positions changed. Tick class replaces head class. A head class with the same tick bitmap keeps the tick book. A tick class, or a changed bitmap, reads tick words again. Either way the new generation drops the price curve.

The dirty mark clears in the same write as the quoting state when the newest watched log is at or before that block.

## Processes and files

One `ratatoskr` process owns both file sets (`--services db,peer` by default). The peer service is the only dialer.

The database service owns `headers.redb` (the header chain), `corpus.redb` (the corpus), `discovery.redb` (the discovery store), `entities.redb` (the venue catalog), and `work.redb` (the work queue). That is `ratatoskr` with `--services db`. `store::service::HeaderChain` opens the header chain. `store::service::Corpus` opens the corpus. `store::service::Catalog` opens the discovery store, the venue catalog, and the work queue. A path ending in `venues.redb` still names that directory.

The peer service owns `peers.redb`, the peer directory. `store::service::Peers` opens that file. That is `ratatoskr` with `--services peer`. A peer-only run opens the peer directory. The default supervisor opens that file before the entity files and stops if the open fails.

The venue catalog holds identities, configuration, quoting state, tick books, price curves, pair conduits, and watch marks. The discovery store holds list cursors, bloom hits, and era1 receipt bytes. The work queue holds leases. Deleting the work queue drops the leases. The pools remain in the venue catalog.

`store::service::Feeds` opens `feeds.redb` for the oracle pipeline and stores `store-model` records. The venue catalog service does not open it. Deleting the history jobs leaves the feeds and the phases. Those writes use immediate durability.

`store::service::Spots` opens `spots.redb` for the spot pipeline and stores `store-model` records. The venue catalog service does not open it. The oracle pipeline does not open it. A pass replaces the spots. Those writes use immediate durability.

The state pipeline opens the data directory it is given. A sample catalog is a copy of identities for a trial. The live catalog is the venue catalog of the full identity set.

A pool identity with no observation stays version 1. An observation appends the block hash, transaction index, and log index and uses version 2. An identity read from a list has no observation. An identity read from a creation event carries the observation. A merge keeps a stored observation when the new identity has none.

### Flock

The writer opens each database in single-writer mode. One process writes a file. Other processes may open that file read-only and follow its commits. A second writer fails with "Database already open." redb commits through two header slots. Header append, peer sightings, venue commits, hit commits, era1 receipt bytes, state writes, corpus writes, cursor writes, and feed writes use immediate durability.

`store::service::Peers` opens `peers.redb` for the dialer. A peer-only process leaves the entity files closed. An oracles-only process leaves the entity files closed and `store::service::Feeds` opens `feeds.redb`. A spots-only process opens the venue catalog and `store::service::Spots` opens `spots.redb`. It leaves `feeds.redb` closed. `store::service::Pools` replaces `univ3-pools.redb`. That file is not imported into the venue catalog.

### Sockets

A colocated pipeline calls the store and the peer service in process. The sockets stay so a client can ask the running service. A client uses the database socket or the peer socket.

`ratatoskr peer status`, `ratatoskr peer fetch`, and `ratatoskr peer census` ask the peer service over its socket.

## Non-goals

- no Portal
- no serving devp2p (outbound Hello port 0 only)
- no second dialer
- no SQL
- no `eth_getLogs` backfill

# Ratatoskr

A local catalog of Ethereum mainnet liquidity, priced from each pool's own quotes.

Routing across decentralized exchanges is a search over pools. The chain records those pools as factory lists and creation logs, and it prices a swap only when a contract is asked, at one size. A search that asks during the search repeats that work for every route and every split of the input. Ratatoskr separates the two. It builds a catalog of the pools and a curve for each pool, and the search reads the curves.

The catalog is filled from outbound execution-layer sessions and from era1 archives of pre-merge history. One process keeps the sessions, the header chain, and the files. The pipelines, the file owners, and the cursor rule are described in [ARCHITECTURE.md](ARCHITECTURE.md).

```sh
cargo run -p ratatoskr
```

That process dials peers, syncs headers, discovers pools, stores a curve for each one, and publishes reference prices on `127.0.0.1:9738`.

```json
{"jsonrpc":"2.0","id":1,"method":"spot","params":{"token":"0xC02aaA39b223FE8D0A0e5C4F27eAD9083C756Cc2","numeraire":"0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48"}}
```

`spot` returns the sale of the token into the numeraire. For the call above, that is raw USDC per raw unit of wrapped ETH: a ratio, the opposite direction when the conduit has one, the number of conduits on the sale, and the earliest block among them. `spots` pages the table. `spots_count` is the number of rows.

## Status

Active development. The workspace version is 0.1.0 and the crates are not published. A stored curve carries a version. Raising it rebuilds every curve from the quote inputs.

## Features

- One process owns the catalog and is the only dialer
- Header chain from genesis: block hash, parent hash, receipts root, and logs bloom
- Pool identities from on-chain lists and from creation logs
- Receipts only for bloom hits: era1 range reads before the merge, peers after it
- Quote inputs stored with the pool: configuration, quoting state, and the tick book
- A price curve equal to the pool's own quote at every kept input
- A pair conduit that merges every direct swap between two tokens
- Routes through the direct pair, one hub, two hubs, and a bounded walk
- Allocation by basket count, with gas charged once per action the plan opens
- Reference prices into wrapped ETH and USDC
- Chainlink feed answers, stored apart from the pools
- Storage in [redb](https://github.com/cberner/redb): one writer per file, readers following its commits

## From a log to a curve

Discovery writes a pool identity before anything is quoted. The identity is the kind, the pool id, the factory or singleton, and the tokens named when the pool was listed. The seed file covers Uniswap v2, SushiSwap v2, PancakeSwap v2, other constant-product factories, Aero, Uniswap v3, SushiSwap v3, PancakeSwap v3, other concentrated factories, Uniswap v4, Balancer v2, Balancer v3, Curve, and Metric.

A factory that keeps an array of pools is read through a lens. The lens is creation code. A client runs it with `eth_call` and no `to`, and the constructor reverts the rows, so any client that can execute a creation call can serve the list. A factory that keeps no array is found by testing logs blooms against the local header chain. A hit is then resolved to the creation log in that block's receipts. Before the merge those receipts are range-read from an era1 file. After the merge they are fetched from a peer. The bytes are kept, so a restart continues from the cursor. Header sync appends the chain and holds its cursor 32 blocks behind the highest block a connected peer has advertised.

The state pipeline runs on identities already stored. Configuration is written once: the tokens, the home contract, a hook, tick spacing, and a concentrated pool's fee. A later read that disagrees is recorded as a mismatch, and the stored configuration stays. Quoting state is the block-pinned record of what moves: reserves, fee, price, in-range liquidity, the tick bitmap, weights, amplification, and the other fields that kind's quote reads. Each successful write is a new generation. The tick book is the liquidity at the ticks the bitmap names. A concentrated pool is fitted once that book is kept.

The curve is a sequence of the pool's own outputs. Fit asks the pool, locally, for at most one hundred positive inputs in each direction. The ends are the smallest input that pays and the last input that still increases the output. Between them, the next input is the size where the straight line between its neighbors misses the pool by the most. A piece stops when that miss is at most one percent of the pool's output. The search spends at most ten thousand quotes per direction. When the input ceiling is reached first, the curve keeps those hundred inputs at the miss it actually reached. An estimate between inputs is the chord, the straight line. At a kept input the stored output is the pool's output. Past the last input the curve is flat. The piece from zero to the first paying input is the ray through that trade. A direction that pays nothing is omitted. A pool with no priced direction stores an empty curve.

A new quoting state drops the curve. The watch marks a pool dirty when a receipt log is newer than its quoting state, and that work is claimed ahead of a quiet pool. A settlement contributes its fills and has no curve.

## From a curve to a trade

A pair conduit is every direct swap that spends one token and pays another. At an input `x` it pays the most those swaps can pay together:

```
F(x) = max { sum f_i(x_i) | x_i >= 0, sum x_i <= x }
```

That value is the slope merge of the member curves. The next unit of input goes to the swap whose marginal output is currently highest. The two directions of one pool belong to opposite conduits. A path through a third token is a composition of conduits.

The searcher builds a route set for a trade. The trade names input tokens with amounts and output tokens with weights. The set holds the direct conduit, a path through one hub, a path through two hubs, and a walk of depth at most eight that names at most sixty-four conduits. A hub is a widely connected token, such as wrapped ETH or a major stablecoin, that can be read with a direct lookup. Native ETH is the zero address. The wrap pays one wrapped token per native token at any size, and the reverse pays one native token per wrapped token.

The optimizer allocates across that set. It bisects the basket count: how many times the output weights can still be paid from the inputs. Gas is the action's units the first time one of its chords receives input. A gas ceiling drops a candidate that would pass it. The objective is the basket count.

A spot is a reference price beside that search. Into wrapped ETH, and into USDC, it is the opening slope of the pool that pays the most on the first piece of the direct conduit. The other direction is stored in the same units. The sale stands when the two disagree. One hub is used only when the direct conduit is absent and both legs agree within a factor of two. A spot stops at that one hub. Native ETH copies the wrapped ETH spot. ETH in wrapped ETH is one for one. The table is rewritten on each pass and served on the local JSON-RPC above.

`seek` prepares trades from the catalog and runs the search. `survey` allocates those trades and prints a score in one numeraire. `survey` opens the venue catalog read-only and follows the writer's commits.

## Running

Settings load from `config/` in the working directory. With no `--data-dir`, the catalog is `data/ratatoskr`.

```sh
cargo run -p ratatoskr
cargo run -p ratatoskr -- --pipeline state
cargo run -p ratatoskr -- peer status
```

`config/process.yaml` selects the services and the pipelines. The default services are the database and the peer. The default pipelines are `headers`, `venues`, `state`, `oracles`, and `spots`. A `--pipeline` list replaces that default.

`peer status`, `peer fetch`, and `peer census` talk to the peer service already running. `peer fetch` reads one block from a session that service holds and prints the discovery hits. `peer census` records the published mainnet DNS peer lists.

The database service owns `headers.redb`, `corpus.redb`, `discovery.redb`, `entities.redb`, and `work.redb`. The peer service owns `peers.redb`. Feed answers live in `feeds.redb`. Spots live in `spots.redb`. Deleting `work.redb` drops leases. The pools remain. Metrics are served on `127.0.0.1:9737`, and `ratatoskr --status` draws them.

The workspace is Rust, edition 2021. Libraries live in `crates/` and take the name of the domain: `venue`, `routing`, `searcher`, `optimizer`, `spot`. The binaries are `ratatoskr`, `seek`, and `survey`. Peer sessions use the reth wire crates at tag `v2.10.0`. The lenses in `contracts/lens` are a Foundry project, and the bytecode checked in beside each contract is what the client sends.

## Documentation

- [ARCHITECTURE.md](ARCHITECTURE.md) — pipelines, file owners, and the cursor rule
- [PROBLEM.md](PROBLEM.md) — the ingestion problem
- [docs/search.md](docs/search.md) — the search problem
- [docs/quotes.md](docs/quotes.md) — a stored curve against a local quote
- [docs/venues.md](docs/venues.md) — the mainnet venues and how each set of pools is listed
- [docs/catalog.md](docs/catalog.md) — who may open the files
- [CONTEXT.md](CONTEXT.md) — the vocabulary of the catalog

## License

Licensed under either of

- Apache License, Version 2.0
- MIT license

at your option.

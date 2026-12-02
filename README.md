# Ratatoskr

A local catalog of Ethereum mainnet liquidity, normalized into quotable venue price curves and liquidity conduits. Designed for efficient convex optimization of parameterized trade scenarios.

## Status

Active development.

## Running

Settings load from `config/` in the working directory. With no `--data-dir`, the catalog is `data/ratatoskr`.

```sh
cargo run -p ratatoskr
cargo run -p ratatoskr -- --pipeline state
cargo run -p ratatoskr -- peer status
```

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

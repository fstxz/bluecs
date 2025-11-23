# bluecs

Archetype-based Entity-Component-System library for Rust.

```toml
[dependencies]
bluecs = "0.1"
```

## Usage

See [usage.md](docs/usage.md) that explains basic things.

See also [examples](examples) for runnable examples. To run an example, execute `cargo run --example basic`.

## Crate features

- `derive`: enables `Component` derive macro
- `serde`: implements serde's traits for some types

None of them are enabled by default.

## Limitations

- No relationships or other advanced features
- Default executor runs on a single thread. And even though `World`, systems and components are `Send + Sync`, current API doesn't provide a way to know which components a given system is accessing, which is required for proper parallelization.

## Acknowledgements

- [Sander Mertens](https://ajmmertens.medium.com/)'s blog
- [Michele Caini](https://skypjack.github.io/)'s blog
- [PROMETHIA-27](https://github.com/PROMETHIA-27)'s [Dependency Injection like Bevy Engine from Scratch](https://promethia-27.github.io/dependency_injection_like_bevy_from_scratch/)

## License

This project is licensed under the [MIT](LICENSE.txt) License.

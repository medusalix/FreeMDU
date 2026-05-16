# FreeMDU Protocol [![crates.io](https://img.shields.io/crates/v/freemdu?logo=rust)](https://crates.io/crates/freemdu) [![docs.rs](https://img.shields.io/docsrs/freemdu?logo=rust)](https://docs.rs/freemdu) [![MSRV](https://img.shields.io/crates/msrv/freemdu?logo=rust)](https://crates.io/crates/freemdu)

The FreeMDU protocol crate implements the proprietary Miele diagnostic protocol. It offers an asynchronous, platform-agnostic API for communicating with Miele appliances via the diagnostic interface.

More details about the interface and the FreeMDU project can be found [here](https://github.com/medusalix/FreeMDU).

## Compatibility

This crate can be used in `no_std` environments and embedded projects, but an allocator is required due to the use of `Box`.

## Optional features

When adding this crate as a dependency, the following optional features can be specified (all disabled by default):

- **`native-serial`**: enables a serial port implementation based on the [`serial2-tokio`](https://crates.io/crates/serial2-tokio) crate (requires `std`)
- **`cli-tools`**: enables all dependencies required for the CLI tools (including the `native-serial` feature)

## Command-line tools

Several tools are provided to work with your devices:

- **`find_keys`**: finds the diagnostic keys of a device using a list of known keys (falling back to brute-force search)
- **`dump_memory`**: reads RAM and ROM data from a supported device and writes them to a file
- **`dump_eeprom`**: reads the EEPROM contents from a supported device and writes them to a file

A tool can be executed with the following command, replacing `<BIN>` with the desired tool name:

```shell
cargo run --features cli-tools --bin <BIN>
```

All tools accept the `--help` flag, providing further information about the supported arguments.

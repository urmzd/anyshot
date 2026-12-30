# anyshot

The `anyshot` binary. A thin CLI wrapper around `anyshot-core` using clap derive.

## Installation

**Shell installer:**

```bash
curl -fsSL https://raw.githubusercontent.com/urmzd/anyshot/main/install.sh | bash
```

**Cargo:**

```bash
cargo install anyshot
```

**GitHub Action:** see the [root README](../../README.md#ci-integration).

## Usage

```
anyshot [COMMAND]

Commands:
  init         Write a starter anyshot.toml in the current directory
  run          Run capture scenes from anyshot.toml (alias: `showme`)
  fonts        List the fonts anyshot can install, or install one by name
  doctor       Check that anyshot can work on this machine
  bootstrap    Install the bundled agent skill and register the MCP server
  mcp          Serve anyshot to agents over MCP
  completions  Print shell completions on stdout
  update       Self-update anyshot to the latest release
  version      Print the current version
  help         Print this message or the help of the given subcommand(s)

Options:
      --format <FORMAT>  Result output: human (on stderr) or json (one document on stdout) [default: human]
  -h, --help             Print help
  -V, --version          Print version
```

### `anyshot run`

```
anyshot run [OPTIONS]

Options:
  -c, --config <PATH>      Path to anyshot.toml (default: auto-discover from cwd)
  -o, --output <DIR>       Output directory (overrides config)
      --formats <FMT,...>  Output formats: png, gif, mp4 (overrides config)
      --verbose            Enable debug logging
      --timeout <MS>       Global timeout in milliseconds [default: 60000]
      --fps <N>            Frames per second (overrides config)
      --seconds <N>        Target output duration in seconds (overrides config)
      --scene-timeout <N>  Per-scene wall-clock timeout in seconds (overrides config)
      --color-scheme <SCHEME>  Emulated prefers-color-scheme for web scenes: light or dark (overrides config)
      --scene <NAME>       Only run scenes matching these names or types [aliases: --scenes]
      --format <FORMAT>    Result output: human (on stderr) or json (one document on stdout) [default: human]
  -h, --help               Print help
```

## Config Discovery

When `--config` is not provided, anyshot walks up from the current directory to the filesystem root looking for `anyshot.toml`. This means you can run `anyshot` from any subdirectory of your project.

## Overrides

`--output` and `--formats` override the corresponding values from `anyshot.toml`. Formats are comma-separated: `--formats png,gif`.

## Timeout

`--timeout` wraps the entire run. If anyshot does not complete within the specified milliseconds the process exits with an error. The default is 60 seconds. Set it higher for slow CI environments or large scene lists.

## Logging

Log level defaults to `info`. Use `--verbose` for `debug` output, or set `RUST_LOG` directly for fine-grained control (e.g. `RUST_LOG=anyshot_core=debug`).

## License

Apache-2.0

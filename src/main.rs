mod cli;

/// Keep errors off machine-readable stdout and exit nonzero on invalid input.
fn main() -> anyhow::Result<()> {
    cli::run()
}

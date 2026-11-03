//! Native entry. The self-reexecuted inspector must never initialize a display.
fn main() {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if arguments
        .first()
        .is_some_and(|arg| arg == gamesetupadvisor::inspection::worker::WORKER_FLAG)
    {
        let Some(arguments) = arguments[1..]
            .iter()
            .map(|arg| arg.to_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
        else {
            std::process::exit(1);
        };
        std::process::exit(gamesetupadvisor::inspection::worker::entry(&arguments));
    }
    std::panic::set_hook(Box::new(|_| eprintln!("Desktop operation failed.")));
    if !arguments.is_empty() {
        eprintln!("Invalid desktop arguments.");
        std::process::exit(2);
    }
    std::process::exit(gamesetupadvisor::desktop::run().into());
}

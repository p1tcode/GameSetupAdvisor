//! Native entry. The self-reexecuted inspector must never initialize a display.
fn main() {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if let Some(code) = gamesetupadvisor::inspection::dispatch_worker(&arguments) {
        std::process::exit(code);
    }
    std::panic::set_hook(Box::new(|_| eprintln!("Desktop operation failed.")));
    if arguments.len() == 2 && arguments[0] == "--launch-splash" {
        let Some(key) = arguments[1].to_str() else {
            eprintln!("Invalid desktop arguments.");
            std::process::exit(2);
        };
        std::process::exit(gamesetupadvisor::desktop::run_launch_splash(key).into());
    }
    if !arguments.is_empty() {
        eprintln!("Invalid desktop arguments.");
        std::process::exit(2);
    }
    std::process::exit(gamesetupadvisor::desktop::run().into());
}

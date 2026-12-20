fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = machineroom_panel::cli::dispatch(&args) {
        std::process::exit(code);
    }
    machineroom_panel::run(args.iter().any(|arg| arg == "--hidden"));
}

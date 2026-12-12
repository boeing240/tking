fn main() {
    if let Err(err) = tking_app::run() {
        eprintln!("tking: {err}");
        std::process::exit(1);
    }
}

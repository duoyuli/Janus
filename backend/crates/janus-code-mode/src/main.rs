//! `janus-code-mode`: runs one `run_code` script for the service, which starts it beside itself
//! (`janus_code_mode::run`). The script and its limits come on stdin; see `janus_code_mode::helper`.

fn main() {
    std::process::exit(janus_code_mode::helper())
}

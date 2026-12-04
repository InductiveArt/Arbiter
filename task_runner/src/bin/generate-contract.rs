use std::env;
use std::io;
use std::io::Read;
use std::io::Write;
use std::process::ExitCode;

use prost::Message;
use protoc_gen_prost::GeneratorResultExt;

// The runner's contract generators as one buf plugin, named by the word
// after it: `prost` writes the messages, `serde` their JSON form. buf hands
// the request on stdin and reads the response from stdout.
fn main() -> ExitCode {
    let mut request = Vec::new();
    if let Err(failed) = io::stdin().read_to_end(&mut request) {
        eprintln!("the request from buf is unread: {failed}");
        return ExitCode::FAILURE;
    }
    let generated = match env::args().nth(1).as_deref() {
        Some("prost") => protoc_gen_prost::execute(&request),
        Some("serde") => protoc_gen_prost_serde::execute(&request),
        _ => {
            eprintln!("name the generator: prost or serde");
            return ExitCode::FAILURE;
        }
    };
    let response = generated.unwrap_codegen_response();
    if let Err(failed) = io::stdout().write_all(&response.encode_to_vec()) {
        eprintln!("the response to buf is unwritten: {failed}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

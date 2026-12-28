//! Print the OpenAPI document generated from the API
//! handlers. The document is a generated artifact and
//! stays out of the repository: CI regenerates it to
//! `backend/openapi.json` (ignored) and diffs the
//! generated client against the committed client.

fn main() {
    println!("{}", praeludium::api::openapi_json());
}

//! Print the OpenAPI document generated from the API
//! handlers. The committed copy lives in
//! `backend/openapi.json`; CI regenerates and diffs it.

fn main() {
    println!("{}", praeludium::api::openapi_json());
}

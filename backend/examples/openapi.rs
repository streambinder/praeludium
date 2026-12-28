//! Print the OpenAPI document generated from the API
//! handlers. The committed copy lives in
//! `backend/openapi.json`, marked as generated in
//! `.gitattributes`; CI regenerates and diffs it and
//! the generated client.

fn main() {
    println!("{}", praeludium::api::openapi_json());
}

use laravel::http::middleware::Throttle;
use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::masked_plates;

pub fn routes(route: &mut Router) {
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));

    route
        .post("/mask-plate", masked_plates::store)
        .middleware(Throttle::per_minute(60).bucket("mask-plate"));
}

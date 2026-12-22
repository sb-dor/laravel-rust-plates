use laravel::prelude::*;

use crate::http::handlers::{masked_plates, welcome};

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);
    route.get("/plates", masked_plates::create);

    route.fallback(async || laravel::abort(404));
}

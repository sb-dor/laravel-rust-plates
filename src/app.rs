use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};

use crate::http::middleware::{HandleInertiaRequests, example_middleware};
use crate::models::User;
use crate::routes;
use crate::services::plates::{self, PlateMasker};

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests))
                    .append(example_middleware);
            });
        })
        .booted(async |app| {
            // Commands boot the application too, so `model:download` has to work before the model exists.
            if plates::model_path().exists() {
                app.resolve::<PlateMasker>().await?;
            } else {
                tracing::warn!("The model is missing. Run `cargo run --release -- model:download` to get it.");
            }

            Ok(())
        })
}

pub fn create() -> Application {
    configure().create()
}

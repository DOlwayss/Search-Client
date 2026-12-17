//! Cœur métier de Search Clients : moteur d'analyse, données, services (sans UI).
//!
//! Chaque fonction portée depuis Python cite sa source (`fichier:ligne`) pour
//! permettre la vérification de parité par lecture (D7 : pas de Python).

pub mod carte;
pub mod engine;
pub mod error;
pub mod fond_carte;
pub mod messages;
pub mod models;
pub mod paths;
pub mod py;
pub mod services;

pub use error::{CoreError, Result};

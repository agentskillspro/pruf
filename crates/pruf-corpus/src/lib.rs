//! # pruf-corpus
//!
//! Test corpus generation for Pruf.
//!
//! This crate generates test prompts for skill validation:
//! - Explicit triggers (direct invocations)
//! - Implicit triggers (contextual invocations)
//! - Negative triggers (prompts that should NOT trigger)
//! - Edge cases (boundary conditions)
//!
//! ## Example
//!
//! ```rust,ignore
//! use pruf_corpus::{generate_corpus, CorpusConfig};
//! use pruf_core::Skill;
//!
//! let config = CorpusConfig::default();
//! let corpus = generate_corpus(&skill, &config).await?;
//!
//! for prompt in corpus.explicit_triggers {
//!     println!("Explicit: {}", prompt);
//! }
//! ```

pub mod config;
pub mod diversity;
pub mod error;
pub mod generator;
pub mod storage;
pub mod types;

pub use config::CorpusConfig;
pub use error::CorpusError;
pub use generator::{generate_boundary_prompts, generate_corpus};
pub use storage::{load_corpus, save_corpus};
pub use diversity::{score_diversity, DiversityReport};
pub use types::{Corpus, Prompt, PromptCategory};

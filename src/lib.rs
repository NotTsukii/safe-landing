//! Put a received file in a folder under the name its sender chose, without trusting that name.
//!
//! ```no_run
//! # fn main() -> std::io::Result<()> {
//! let path = safe_landing::place("tmp/upload-1".as_ref(), "Downloads".as_ref(), "../CON.txt")?;
//! assert_eq!(path, std::path::Path::new("Downloads/_CON.txt"));
//! # Ok(())
//! # }
//! ```

#![warn(missing_docs)]

mod name;
mod place;

pub use name::clean_name;
pub use place::place;

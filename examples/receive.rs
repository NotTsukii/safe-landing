//! Reads a file from standard input, as if it came from the network:
//! `cargo run --example receive -- FOLDER NAME < file`

use std::fs::{self, File};
use std::io;
use std::path::PathBuf;

fn main() -> io::Result<()> {
    let mut arguments = std::env::args().skip(1);
    let (Some(folder), Some(name)) = (arguments.next(), arguments.next()) else {
        eprintln!("usage: receive FOLDER NAME < file");
        std::process::exit(2);
    };
    let folder = PathBuf::from(folder);
    // Inside the destination, so that both are on the same disk.
    let partial = folder.join(format!(".partial-{}", std::process::id()));
    let mut file = File::create_new(&partial)?;
    let placed = io::copy(&mut io::stdin(), &mut file)
        .and_then(|_| file.sync_all())
        .and_then(|()| safe_landing::place(&partial, &folder, &name));
    match placed {
        Ok(path) => println!("{}", path.display()),
        Err(error) => {
            let _ = fs::remove_file(&partial);
            return Err(error);
        }
    }
    Ok(())
}

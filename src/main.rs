use std::path::PathBuf;

use anyhow::Result;
use gitk_live::git::Repo;

fn main() -> Result<()> {
    let path = std::env::args_os().nth(1).map_or_else(|| PathBuf::from("."), PathBuf::from);
    let repo = Repo::discover(&path)?;
    let refs = repo.refs()?;
    for commit in repo.commits()? {
        let names: Vec<&str> = refs
            .by_commit
            .get(&commit.id)
            .map(|list| list.iter().map(|r| r.name.as_str()).collect())
            .unwrap_or_default();
        println!("{} {:?} {} ({})", &commit.id[..8], names, commit.subject, commit.author);
    }
    Ok(())
}

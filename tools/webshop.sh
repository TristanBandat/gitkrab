#!/bin/bash
# Creates the "webshop" demo repository shown in docs/screenshot.png and
# docs/screenshot-dark.png: branches, tags, a merge, origin/main, and staged
# and unstaged changes. The README says how to take the screenshots.
#
# Usage: tools/webshop.sh DIRECTORY    (DIRECTORY must not exist yet)
set -euo pipefail
if [ $# -ne 1 ]; then
    echo "Usage: $0 DIRECTORY" >&2
    exit 2
fi
dir=$1
if [ -e "$dir" ]; then
    echo "$dir already exists" >&2
    exit 1
fi
git init -q -b main "$dir"
cd "$dir"
# The same commits on every machine, whatever the user's git configuration.
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null

commit() { # name date message
    local name=$1 date=$2 message=$3
    GIT_AUTHOR_NAME=$name GIT_AUTHOR_EMAIL="${name,,}@example.com" \
    GIT_COMMITTER_NAME=$name GIT_COMMITTER_EMAIL="${name,,}@example.com" \
    GIT_AUTHOR_DATE="$date +0000" GIT_COMMITTER_DATE="$date +0000" \
        git commit -q -m "$message" "${@:4}"
}
merge() { # name date branch
    local name=$1 date=$2 branch=$3
    GIT_AUTHOR_NAME=$name GIT_AUTHOR_EMAIL="${name,,}@example.com" \
    GIT_COMMITTER_NAME=$name GIT_COMMITTER_EMAIL="${name,,}@example.com" \
    GIT_AUTHOR_DATE="$date +0000" GIT_COMMITTER_DATE="$date +0000" \
        git merge -q --no-ff -m "Merge branch '$branch'" "$branch"
}

mkdir src
printf 'fn main() {\n    println!("webshop");\n}\n' > src/main.rs
git add . && commit Ada "2026-11-29 13:30:00" "Initial commit"

cat > src/cart.rs <<'EOF'
pub struct Item {
    pub name: String,
    pub price: u32,
    pub count: u32,
}

pub struct Cart {
    pub items: Vec<Item>,
}
EOF
git add . && commit Ada "2026-11-29 15:00:00" "Add shopping cart"
git tag v0.1

git checkout -q -b feature/login
printf 'pub fn login(name: &str) -> bool {\n    !name.is_empty()\n}\n' > src/login.rs
git add . && commit Grace "2026-11-29 16:30:00" "Add login form"
printf '\npub fn logout() {}\n' >> src/login.rs
git add . && commit Grace "2026-11-29 18:00:00" "Add logout"

git checkout -q main
cat >> src/cart.rs <<'EOF'

impl Cart {
    pub fn total(&self) -> u32 {
        self.items.iter().map(|i| i.price).sum()
    }
}
EOF
git add . && commit Linus "2026-11-29 19:30:00" "Calculate the total"
printf '# webshop\n\nA small shop.\n' > README.md
git add . && commit Ada "2026-11-29 21:00:00" "Add a README"
merge Ada "2026-11-29 22:30:00" feature/login

git checkout -q -b fix/rounding
sed -i 's/map(|i| i.price)/map(|i| i.price * i.count)/' src/cart.rs
git add . && commit Linus "2026-11-30 00:00:00" "Respect the number of items in the total"
git checkout -q main
merge Ada "2026-11-30 01:30:00" fix/rounding
git tag v0.2
git update-ref refs/remotes/origin/main HEAD

git checkout -q -b feature/search main
printf 'pub fn search(name: &str) -> Vec<String> {\n    vec![name.to_string()]\n}\n' > src/search.rs
git add . && commit Grace "2026-11-30 03:00:00" "Search by product name"
git checkout -q main
printf '\nStart it with `cargo run`.\n' >> README.md
git add . && commit Ada "2026-11-30 04:30:00" "Explain how to start it"

# Staged and unstaged changes.
printf 'fn main() {\n    println!("webshop 0.3");\n}\n' > src/main.rs
git add src/main.rs
printf '\nPull requests are welcome.\n' >> README.md

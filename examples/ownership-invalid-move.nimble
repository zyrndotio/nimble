module ownership_invalid_move

use standard.console

fn main() {
    let original = "moved"
    let transferred = original
    console.write(original)
}

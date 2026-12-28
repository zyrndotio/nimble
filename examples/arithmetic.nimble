module arithmetic

use standard.console

fn combine(left: Integer, right: Integer) -> Integer {
    give left * 2 + right
}

fn main() {
    let result = combine(6, 3) / 3
    console.write(result)
}

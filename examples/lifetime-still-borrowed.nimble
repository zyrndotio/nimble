module lifetime_still_borrowed

use standard.console

fn main() {
    var number = 7
    let view = &number
    number = 8
    console.write(*view)
}

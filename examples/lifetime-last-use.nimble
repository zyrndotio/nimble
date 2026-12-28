module lifetime_last_use

use standard.console

fn main() {
    var number = 7
    let view = &number
    console.write(*view)
    number = 8
    console.write(number)
}

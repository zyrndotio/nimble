module recursion

use standard.console

fn factorial(value: Integer) -> Integer {
    when value <= 1 {
        give 1
    } otherwise {
        give value * factorial(value - 1)
    }
}

fn main() {
    console.write(factorial(5))
}

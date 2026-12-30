module rop_helpers
use standard.console

state quantity: Integer = 3
derive adjusted: Integer depends (quantity) = add_one(double(quantity))

fn double(value: Integer) -> Integer {
    let result = value * 2
    give result
}

fn add_one(value: Integer) -> Integer {
    give value + 1
}

fn main() {
    console.write(adjusted)
    update quantity = 4
    console.write(adjusted)
}

module RelationshipExample
use standard.console

state unit_price: Integer = 10
state quantity: Integer = 2

derive subtotal: Integer depends (unit_price, quantity) = unit_price * quantity
derive tax: Integer depends (subtotal) = subtotal / 10
derive total: Integer depends (subtotal, tax) = subtotal + tax

fn main() {
    console.write(total)
    update unit_price = 20
    console.write(total)
}

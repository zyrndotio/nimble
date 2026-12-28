module type_errors

fn area(width: Integer, height: Integer) -> Integer {
    give width * height
}

fn main() {
    let size: Text = area(2, 3)
    let other = area(1.5)
    missing = 1
}

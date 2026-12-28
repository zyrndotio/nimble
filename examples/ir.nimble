module ir_demo

use standard.console

const BASE: Integer = 2
var CALLS: Integer = 0

type Point {
    x: Integer
}

enum Status {
    Ready
    Counted(Integer)
}

fn increment(value: &mut Integer) {
    *value = *value + 1
}

fn add_base(value: Integer) -> Integer {
    give value + BASE
}

fn main() {
    var count: Integer = add_base(1)
    increment(&mut count)

    let point = Point { x: count }
    let values: List<Integer> = [point.x, BASE]
    let first = values[0]
    let status = Status.Counted(first)

    when first > 0 {
        console.write(first)
    } otherwise {
        console.write("none")
    }

    each value in values {
        console.write(value)
    }

    CALLS = CALLS + 1
}

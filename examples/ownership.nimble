module ownership

use standard.console

fn rename(value: Text) -> Text {
    give value
}

fn increment(value: &mut Integer) {
    *value = *value + 1
}

fn main() {
    let original = "Nimble"
    let renamed = rename(original)
    console.write(renamed)
    console.write(renamed)

    var count = 1
    when true {
        let shared_a = &count
        let shared_b = &count
        console.write(*shared_a + *shared_b)
    }

    increment(&mut count)
    console.write(count)
}

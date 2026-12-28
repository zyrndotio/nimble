module flow

use standard.console

fn main() {
    let enabled = true && !false
    var count: Integer = 0

    when enabled || false {
        while count < 3 {
            count = count + 1
        }
    } otherwise {
        count = 10
    }

    console.write(count)
}

module ownership_partial_move

use standard.console

type Person { name: Text, age: Integer }

fn main() {
    var person = Person { name: "Nim", age: 12 }
    let old_name = person.name
    console.write(old_name)
    console.write(person.age)
    person.name = "Nimble"
    console.write(person.name)
}

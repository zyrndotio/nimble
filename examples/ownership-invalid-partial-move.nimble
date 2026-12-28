module ownership_invalid_partial_move

type Person { name: Text, age: Integer }

fn take(person: Person) {}

fn main() {
    let person = Person { name: "Nim", age: 12 }
    let name = person.name
    take(person)
}

module tour

use standard.console as console

const MAX_USERS = 1_000

type User {
    id: Integer
    username: Text
    active: Boolean
}

enum ConnectionState {
    Disconnected
    Connected
    Failed
}

fn add(a: Integer, b: Integer) -> Integer {
    give a + b
}

fn update(value: &mut Integer) {
    *value = *value + 1
}

fn main() {
    var score: Integer = add(10, 20)
    update(&mut score)

    let user = User {
        id: 1,
        username: "Developer",
        active: true
    }

    let scores: Map<Text, Integer> = {
        "Alex": 100,
        "Sam": 95
    }

    when user.active && score >= MAX_USERS {
        console.write("Welcome, {user.username}!")
    } otherwise when score > 0 {
        console.write("Score: {score}")
    } otherwise {
        console.write("None")
    }

    each number in 1..10 {
        console.write(number)
    }

    while score > 0 {
        score = score - 1
    }
}

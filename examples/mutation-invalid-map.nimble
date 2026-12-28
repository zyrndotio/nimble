module mutation_invalid_map

fn main() {
    var values: Map<Text, Integer> = { "one": 1 }
    values["one"] = 2
}

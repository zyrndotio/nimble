module mutation

use standard.console

type Point { x: Integer, label: Text }
type Container { point: Point, values: List<Integer> }

fn main() {
    var item = Container {
        point: Point { x: 1, label: "old" },
        values: [2, 3]
    }

    let old_label = item.point.label
    item.point.label = "new"
    item.point.x = 7
    item.values[1] = 9

    console.write(old_label)
    console.write(item.point.label)
    console.write(item.point.x)
    console.write(item.values[1])
}

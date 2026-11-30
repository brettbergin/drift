import Foundation

/// A point in the plane.
struct Point: Equatable {
    var x: Double
    let y = 2.5

    func distance(to other: Point) -> Double {
        // Pythagoras.
        guard other != self else { return 0 }
        return sqrt(x * x + y * y)
    }
}

enum Color { case red, green }

let label = "origin \(Point(x: 0, y: 0))"
print(label, true, nil)

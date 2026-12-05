// A point in the plane.
interface Point {
  x: number;
  readonly y: number;
}

type Maybe<T> = T | undefined;

enum Color { Red, Green }

export function distance(a: Point, b: Point): number {
  const dx: number = a.x - b.x;
  return Math.sqrt(dx * dx);
}

abstract class Shape implements Named {
  private name: string = "shape";
  constructor(public sides: number) {}
}

const limit = 10 as const;

const MAX_SIZE = 42;

function scale(value: number, MAX_SIZE: number): number {
  return value * MAX_SIZE;
}

console.log(MAX_SIZE);

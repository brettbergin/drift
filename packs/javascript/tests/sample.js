// Greets people.
import { readFile } from "node:fs/promises";

const MAX_SIZE = 42;

class Greeter extends Base {
  greet(name) {
    if (name === null) {
      return undefined;
    }
    return `hello ${name}\n` + this.suffix;
  }
}

async function main() {
  const text = await readFile("a.txt", "utf8");
  console.log(text.length, 3.14, true, /ab+c/g);
}

const view = <div className="app">{text}</div>;

function scale(value, MAX_SIZE) {
  return value * MAX_SIZE;
}

console.log(MAX_SIZE);

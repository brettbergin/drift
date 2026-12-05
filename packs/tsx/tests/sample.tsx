import React from "react";

interface Props {
  title: string;
}

// A heading.
export function Heading({ title }: Props): JSX.Element {
  const count: number = 3;
  return (
    <h1 className="big" onClick={() => alert(title)}>
      {title} {count}
    </h1>
  );
}

const MAX_SIZE = 42;

function scale(value: number, MAX_SIZE: number): number {
  return value * MAX_SIZE;
}

console.log(MAX_SIZE);

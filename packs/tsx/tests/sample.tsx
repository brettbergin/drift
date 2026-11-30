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

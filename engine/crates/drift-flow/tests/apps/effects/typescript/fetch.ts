// The folder's own file, exporting a name the runtime has too.
import { get } from "node:http";

export function fetch(url: string): Promise<string> {
  return new Promise((resolve, reject) => {
    const asked = get(url, (answer) => { // => net.http:node:http:get
      let text = "";
      answer.on("data", (piece: string) => (text += piece));
      answer.on("end", () => resolve(text));
    });
    asked.on("error", reject);
  });
}

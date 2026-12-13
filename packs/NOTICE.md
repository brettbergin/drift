# Where the packs' queries come from

Each pack's `queries/` began as the queries its grammar's repository
ships, at the commit the pack's `language.toml` pins. Where drift
changed one, the file says so at its top, and so does a file that is
drift's own (Python's and Rust's `locals.scm`, whose grammars have
none). The grammars themselves are not in this repository: `make
grammars` fetches each at its pinned commit and builds it.

Every one of these repositories is under the MIT License, below.

| Pack | Repository | Copyright |
|---|---|---|
| bash | https://github.com/tree-sitter/tree-sitter-bash | (c) 2017 Max Brunsfeld |
| c | https://github.com/tree-sitter/tree-sitter-c | (c) 2014 Max Brunsfeld |
| cpp | https://github.com/tree-sitter/tree-sitter-cpp | (c) 2014 Max Brunsfeld |
| csharp | https://github.com/tree-sitter/tree-sitter-c-sharp | (c) 2014-2023 Max Brunsfeld, Damien Guard, Amaan Qureshi, and contributors. |
| css | https://github.com/tree-sitter/tree-sitter-css | (c) 2018 Max Brunsfeld |
| dockerfile | https://github.com/camdencheek/tree-sitter-dockerfile | (c) 2021 Camden Cheek |
| go | https://github.com/tree-sitter/tree-sitter-go | (c) 2014 Max Brunsfeld |
| html | https://github.com/tree-sitter/tree-sitter-html | (c) 2014 Max Brunsfeld |
| java | https://github.com/tree-sitter/tree-sitter-java | (c) 2017 Ayman Nadeem |
| javascript | https://github.com/tree-sitter/tree-sitter-javascript | (c) 2014 Max Brunsfeld |
| json | https://github.com/tree-sitter/tree-sitter-json | (c) 2014 Max Brunsfeld |
| kotlin | https://github.com/fwcd/tree-sitter-kotlin | (c) 2019 fwcd |
| make | https://github.com/tree-sitter-grammars/tree-sitter-make | (c) 2021 Alexandre A. Muller |
| markdown, markdown_inline | https://github.com/tree-sitter-grammars/tree-sitter-markdown | (c) 2021 Matthias Deiml |
| php | https://github.com/tree-sitter/tree-sitter-php | (c) 2017 Josh Vera, GitHub and (c) 2019 Max Brunsfeld, Amaan Qureshi, Christian Frøystad, Caleb White |
| python | https://github.com/tree-sitter/tree-sitter-python | (c) 2016 Max Brunsfeld |
| ruby | https://github.com/tree-sitter/tree-sitter-ruby | (c) 2016 Rob Rix |
| rust | https://github.com/tree-sitter/tree-sitter-rust | (c) 2017 Maxim Sokolov |
| swift | https://github.com/alex-pinkus/tree-sitter-swift | (c) 2021 alex-pinkus |
| toml | https://github.com/tree-sitter-grammars/tree-sitter-toml | (c) Ika |
| typescript, tsx | https://github.com/tree-sitter/tree-sitter-typescript | (c) 2017 Max Brunsfeld |
| yaml | https://github.com/tree-sitter-grammars/tree-sitter-yaml | (c) 2024 tree-sitter-grammars contributors, (c) 2019-2021 Ika |

The Markdown queries say at their top that they came to that
repository from nvim-treesitter
(https://github.com/nvim-treesitter/nvim-treesitter), which is under
the Apache License, Version 2.0
(https://www.apache.org/licenses/LICENSE-2.0).

## The MIT License

Permission is hereby granted, free of charge, to any person obtaining a
copy of this software and associated documentation files (the
"Software"), to deal in the Software without restriction, including
without limitation the rights to use, copy, modify, merge, publish,
distribute, sublicense, and/or sell copies of the Software, and to
permit persons to whom the Software is furnished to do so, subject to
the following conditions:

The above copyright notice and this permission notice shall be included
in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS
OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT,
TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE
SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

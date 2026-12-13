// A constant inside a namespace.
namespace example {
constexpr int answer() { return 42; }
}
int main() { return example::answer(); }

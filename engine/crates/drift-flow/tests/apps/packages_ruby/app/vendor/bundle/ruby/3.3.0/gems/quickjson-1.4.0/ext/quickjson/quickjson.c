#include <ruby.h>

static VALUE dump(VALUE self, VALUE object) { return object; }

void Init_quickjson(void) {
    VALUE module = rb_define_module("QuickJson");
    rb_define_module_function(module, "dump", dump, 1);
    rb_define_class("QuickParser", rb_cObject);
}

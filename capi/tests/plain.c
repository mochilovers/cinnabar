#define _CRT_SECURE_NO_WARNINGS

#include "cinnabar.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(what)                                                \
    do                                                             \
    {                                                              \
        if (!(what))                                               \
        {                                                          \
            fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #what); \
            exit(1);                                               \
        }                                                          \
    } while (0)

static const char source[] = "#include maps\\lib;\n\nmain()\n{\n    x = mymod_print(helper(1));\n    self mymod_heal(x);\n}\n";
static const char library[] = "helper(a)\n{\n    return a;\n}\n";

struct seen
{
    int asked;
    int names;
    cinnabar_context *context;
};

static void include(void *user, const char *name, size_t size, cinnabar_included *file)
{
    struct seen *seen = user;
    uint64_t id = 0;
    seen->asked++;
    CHECK(size == strlen(name));
    CHECK(cinnabar_add(seen->context, CINNABAR_FUNCTION, "added_while_reading", CINNABAR_NUL, CINNABAR_ANY, &id, NULL) == CINNABAR_OK);
    CHECK(cinnabar_remove(seen->context, CINNABAR_FUNCTION, "added_while_reading", CINNABAR_NUL, NULL) == CINNABAR_OK);
    if (strcmp(name, "maps/lib.gsc") == 0)
    {
        cinnabar_include_source(file, library, sizeof(library) - 1);
    }
}

static bool each(void *user, const char *name, size_t size, uint64_t id)
{
    struct seen *seen = user;
    CHECK(size == strlen(name) && size > 0 && id > 0);
    seen->names++;
    return seen->names < 10;
}

static void refuses(void *user, const char *name, size_t size, cinnabar_included *file)
{
    (void)size;
    CHECK(strcmp(name, "maps/lib.gsc") == 0);
    cinnabar_include_refuse(file, user, CINNABAR_NUL);
}

static void gives_script(void *user, const char *name, size_t size, cinnabar_included *file)
{
    (void)name;
    (void)size;
    cinnabar_include_script(file, user);
}

static void gives_compiled(void *user, const char *name, size_t size, cinnabar_included *file)
{
    size_t bytecode = 0;
    size_t stack = 0;
    const uint8_t *first = cinnabar_script_data(user, CINNABAR_BYTECODE, &bytecode);
    const uint8_t *second = cinnabar_script_data(user, CINNABAR_STACK, &stack);
    (void)name;
    (void)size;
    cinnabar_include_compiled(file, first, bytecode, second, stack);
}

static void gives_functions(void *user, const char *name, size_t size, cinnabar_included *file)
{
    size_t count = 0;
    const char *names = cinnabar_buffer_data(user, &count);
    (void)name;
    (void)size;
    cinnabar_include_functions(file, names, count);
}

static void includes(const cinnabar_context *context, const cinnabar_script *want)
{
    cinnabar_options options;
    cinnabar_script *lib = NULL;
    cinnabar_script *copy = NULL;
    cinnabar_script *script = NULL;
    cinnabar_buffer *names = NULL;
    cinnabar_fault *fault = NULL;
    const uint8_t *bytecode = NULL;
    const uint8_t *stack = NULL;
    size_t stack_size = 0;
    size_t size = 0;
    int way = 0;
    memset(&options, 0, sizeof(options));
    options.size = sizeof(options);
    CHECK(cinnabar_compile(context, library, CINNABAR_NUL, "maps/lib.gsc", CINNABAR_NUL, NULL, &lib, NULL) == CINNABAR_OK);
    CHECK(cinnabar_functions(context, library, CINNABAR_NUL, "maps/lib.gsc", CINNABAR_NUL, NULL, &names, NULL) == CINNABAR_OK);
    CHECK(strcmp(cinnabar_buffer_data(names, NULL), "helper") == 0);
    for (way = 0; way < 3; way++)
    {
        options.include = way == 0 ? gives_script : way == 1 ? gives_compiled : gives_functions;
        options.user = way == 2 ? (void *)names : (void *)lib;
        CHECK(cinnabar_compile(context, source, CINNABAR_NUL, "t.gsc", CINNABAR_NUL, &options, &script, NULL) == CINNABAR_OK);
        CHECK(memcmp(cinnabar_script_data(script, CINNABAR_BYTECODE, &size), cinnabar_script_data(want, CINNABAR_BYTECODE, NULL), size) == 0);
        cinnabar_script_free(script);
    }
    options.include = refuses;
    options.user = "not today";
    CHECK(cinnabar_compile(context, source, CINNABAR_NUL, "t.gsc", CINNABAR_NUL, &options, &script, &fault) == CINNABAR_MISTAKE);
    CHECK(cinnabar_fault_line(fault) == 1 && strstr(cinnabar_fault_said(fault, NULL), "not today") != NULL);
    cinnabar_fault_free(fault);
    cinnabar_buffer_free(names);

    bytecode = cinnabar_script_data(lib, CINNABAR_BYTECODE, &size);
    stack = cinnabar_script_data(lib, CINNABAR_STACK, &stack_size);
    CHECK(cinnabar_script_new(bytecode, size, stack, stack_size, NULL, 0, &copy, NULL) == CINNABAR_OK);
    CHECK(memcmp(cinnabar_script_data(copy, CINNABAR_STACK, &size), stack, stack_size) == 0 && size == stack_size);
    cinnabar_script_data(copy, CINNABAR_DEVMAP, &size);
    CHECK(size == 0);
    cinnabar_script_free(copy);
    cinnabar_script_free(lib);
}

static void defines(void)
{
    static const char asks[] = "main()\n{\n    level.a = FLAG;\n    level.b = LIMIT;\n}\n";
    static const char empty[] = "main()\n{\n    level.a = 1 NOTHING;\n}\n";
    cinnabar_context *context = cinnabar_context_new(CINNABAR_IW5);
    cinnabar_define given[] = { { "FLAG", NULL }, { "LIMIT=30", NULL } };
    cinnabar_options options;
    cinnabar_script *script = NULL;
    cinnabar_buffer *text = NULL;
    memset(&options, 0, sizeof(options));
    options.size = sizeof(options);
    options.build = CINNABAR_PROD;
    options.devmap = CINNABAR_DEVMAP_WITHOUT;
    options.defines = given;
    options.define_count = 2;
    CHECK(cinnabar_compile(context, asks, CINNABAR_NUL, "t.gsc", CINNABAR_NUL, &options, &script, NULL) == CINNABAR_OK);
    CHECK(cinnabar_decompile(context, script, &text, NULL) == CINNABAR_OK);
    CHECK(strstr(cinnabar_buffer_data(text, NULL), "level.a = 1;") && strstr(cinnabar_buffer_data(text, NULL), "level.b = 30;"));
    cinnabar_buffer_free(text);
    cinnabar_script_free(script);
    given[0].name = "NOTHING";
    given[0].text = "";
    CHECK(cinnabar_check(context, empty, CINNABAR_NUL, "t.gsc", CINNABAR_NUL, &options, NULL) == CINNABAR_OK);
    given[0].text = NULL;
    CHECK(cinnabar_check(context, empty, CINNABAR_NUL, "t.gsc", CINNABAR_NUL, &options, NULL) == CINNABAR_MISTAKE);
    given[0].name = "";
    CHECK(cinnabar_check(context, empty, CINNABAR_NUL, "t.gsc", CINNABAR_NUL, &options, NULL) == CINNABAR_MISUSE);
    given[0].name = NULL;
    CHECK(cinnabar_check(context, empty, CINNABAR_NUL, "t.gsc", CINNABAR_NUL, &options, NULL) == CINNABAR_MISUSE);
    cinnabar_context_free(context);
}

static void lists(void)
{
    static const char words[] = "mymod_ready\nmymod_event";
    cinnabar_context *context = cinnabar_context_new(CINNABAR_BO6);
    cinnabar_context *other = cinnabar_context_new(CINNABAR_JUP);
    cinnabar_context *copy = NULL;
    uint64_t id = 0;
    char name[16];
    CHECK(strcmp(cinnabar_kind_name(CINNABAR_FUNCTION), "function") == 0 && cinnabar_kind_name(99) == NULL);
    CHECK(cinnabar_kind_from_name("omnvar", CINNABAR_NUL) == CINNABAR_OMNVAR && cinnabar_kind_from_name("omnibus", 7) == 0);
    CHECK(cinnabar_id(other, CINNABAR_FUNCTION, "getentarray", CINNABAR_NUL, &id) == CINNABAR_OK);
    CHECK(cinnabar_name(other, CINNABAR_FUNCTION, id, name, sizeof(name)) == 11 && strcmp(name, "getentarray") == 0);
    CHECK(cinnabar_learn(context, words, sizeof(words) - 1) == 2);
    cinnabar_share(other, context);
    copy = cinnabar_context_copy(context);
    cinnabar_context_free(context);
    CHECK(cinnabar_context_game(copy) == CINNABAR_BO6);
    CHECK(cinnabar_id(copy, CINNABAR_FUNCTION, "mymod_ready", CINNABAR_NUL, &id) == CINNABAR_OK);
    CHECK(cinnabar_name(copy, CINNABAR_FUNCTION, id, name, sizeof(name)) == 11 && strcmp(name, "mymod_ready") == 0);
    CHECK(cinnabar_id(other, CINNABAR_FUNCTION, "mymod_ready", CINNABAR_NUL, &id) == CINNABAR_OK);
    CHECK(cinnabar_name(other, CINNABAR_FUNCTION, id, name, 4) == 11 && strcmp(name, "mym") == 0);
    cinnabar_context_free(copy);
    cinnabar_context_free(other);
}

static size_t whole(const char *folder, const char *name, uint8_t *to, size_t room)
{
    char path[1024];
    size_t size = 0;
    FILE *file = NULL;
    snprintf(path, sizeof(path), "%s/%s", folder, name);
    file = fopen(path, "rb");
    CHECK(file != NULL);
    size = fread(to, 1, room, file);
    CHECK(size > 0 && size < room);
    fclose(file);
    return size;
}

static void files(const char *folder)
{
    static uint8_t bytes[1 << 16];
    size_t size = whole(folder, "black_ops.gscc", bytes, sizeof(bytes));
    cinnabar_context *names = cinnabar_context_new(CINNABAR_BO7);
    cinnabar_buffer *text = NULL;
    cinnabar_script *script = NULL;
    cinnabar_zone *zone = NULL;
    const cinnabar_entry *entries = NULL;
    size_t count = 0;
    CHECK(cinnabar_object_decompile(NULL, bytes, size, NULL, 0, &text, NULL) == CINNABAR_OK);
    CHECK(strstr(cinnabar_buffer_data(text, NULL), "function autoexec ") && !strstr(cinnabar_buffer_data(text, NULL), "mymod_start"));
    cinnabar_buffer_free(text);
    CHECK(cinnabar_learn(names, "mymod_start", CINNABAR_NUL) == 1);
    CHECK(cinnabar_object_decompile(names, bytes, size, NULL, 0, &text, NULL) == CINNABAR_OK);
    CHECK(strstr(cinnabar_buffer_data(text, NULL), "function autoexec mymod_start(") != NULL);
    cinnabar_buffer_free(text);
    CHECK(cinnabar_object_disassemble(names, bytes, size, NULL, 0, &text, NULL) == CINNABAR_OK);
    CHECK(strstr(cinnabar_buffer_data(text, NULL), "sub:mymod_start") != NULL);
    cinnabar_buffer_free(text);
    cinnabar_context_free(names);

    size = whole(folder, "ghosts.ff", bytes, sizeof(bytes));
    CHECK(cinnabar_zone_open(bytes, size - 9, &zone, NULL) == CINNABAR_UNREADABLE && zone == NULL);
    CHECK(cinnabar_zone_open(bytes, size, &zone, NULL) == CINNABAR_OK && cinnabar_zone_game(zone) == CINNABAR_IW6);
    entries = cinnabar_zone_scripts(zone, &count);
    CHECK(count == 1 && strcmp(entries[0].name.data, "maps/mp/alien/_hive.gscbin") == 0 && entries[0].name.size == 26);
    CHECK(cinnabar_script_open(entries[0].data, entries[0].size, &script, NULL) == CINNABAR_OK);
    names = cinnabar_context_new(cinnabar_zone_game(zone));
    CHECK(cinnabar_decompile(names, script, &text, NULL) == CINNABAR_OK);
    CHECK(strstr(cinnabar_buffer_data(text, NULL), "level.rounds = 3;") != NULL);
    cinnabar_buffer_free(text);
    cinnabar_script_free(script);
    cinnabar_context_free(names);
    cinnabar_zone_free(zone);
    cinnabar_zone_free(NULL);
}

int main(int count_given, char **given)
{
    char name[64];
    struct seen seen = { 0, 0, NULL };
    cinnabar_options options;
    cinnabar_context *context = cinnabar_context_new(CINNABAR_H1);
    cinnabar_script *script = NULL;
    cinnabar_script *copy = NULL;
    cinnabar_buffer *text = NULL;
    cinnabar_fault *fault = NULL;
    cinnabar_assembly *assembly = NULL;
    const cinnabar_instruction *instructions = NULL;
    const uint8_t *bytecode = NULL;
    uint64_t print = 0;
    uint64_t heal = 0;
    uint64_t found = 0;
    size_t size = 0;
    size_t count = 0;
    size_t at = 0;

    memset(&options, 0, sizeof(options));
    options.size = sizeof(options);
    CHECK(cinnabar_abi() == CINNABAR_ABI && strchr(cinnabar_version(), '.') != NULL);
    CHECK(strcmp(cinnabar_game_name(CINNABAR_H1), "h1") == 0);
    CHECK(cinnabar_game_from_name("MWR", CINNABAR_NUL) == CINNABAR_H1);
    CHECK(cinnabar_game_from_name("quake", CINNABAR_NUL) == 0 && cinnabar_game_name(99) == NULL);
    CHECK(cinnabar_context_new(99) == NULL && cinnabar_context_new(0) == NULL);
    CHECK(context != NULL && cinnabar_context_game(context) == CINNABAR_H1);

    CHECK(cinnabar_add(context, CINNABAR_FUNCTION, "MyMod_Print", 11, 0x7F01, &print, &fault) == CINNABAR_OK);
    CHECK(print == 0x7F01 && fault == NULL);
    CHECK(cinnabar_add(context, CINNABAR_METHOD, "mymod_heal", CINNABAR_NUL, CINNABAR_ANY, &heal, NULL) == CINNABAR_OK);
    CHECK(cinnabar_add(context, CINNABAR_FUNCTION, "mymod_print", CINNABAR_NUL, 5, NULL, &fault) == CINNABAR_TAKEN);
    CHECK(cinnabar_fault_status(fault) == CINNABAR_TAKEN && strstr(cinnabar_fault_said(fault, &size), "already defined") != NULL);
    CHECK(size == strlen(cinnabar_fault_said(fault, NULL)));
    cinnabar_fault_free(fault);
    CHECK(cinnabar_add(context, CINNABAR_FUNCTION, "mymod_far", CINNABAR_NUL, 0x10000, NULL, NULL) == CINNABAR_RANGE);
    CHECK(cinnabar_add(context, CINNABAR_OPCODE, "x", 1, 1, NULL, NULL) == CINNABAR_FIXED);
    CHECK(cinnabar_add(context, 77, "x", 1, 1, NULL, NULL) == CINNABAR_MISUSE);
    CHECK(cinnabar_add(NULL, CINNABAR_FUNCTION, "x", 1, 1, NULL, NULL) == CINNABAR_MISUSE);
    CHECK(cinnabar_add(context, CINNABAR_FUNCTION, NULL, CINNABAR_NUL, 1, NULL, NULL) == CINNABAR_MISUSE);

    CHECK(cinnabar_id(context, CINNABAR_FUNCTION, "mymod_print", CINNABAR_NUL, &found) == CINNABAR_OK && found == print);
    CHECK(cinnabar_id(context, CINNABAR_FUNCTION, "mymod_none", CINNABAR_NUL, &found) == CINNABAR_UNKNOWN);
    CHECK(cinnabar_name(context, CINNABAR_FUNCTION, print, name, sizeof(name)) == 11 && strcmp(name, "mymod_print") == 0);
    CHECK(cinnabar_name(context, CINNABAR_FUNCTION, print, name, 6) == 11 && strcmp(name, "mymod") == 0);
    CHECK(cinnabar_name(context, CINNABAR_FUNCTION, print, NULL, 0) == 11);
    CHECK(cinnabar_name(context, CINNABAR_FUNCTION, 0x7FFF, name, sizeof(name)) == 0 && name[0] == 0);
    CHECK(cinnabar_shown(context, CINNABAR_FUNCTION, 0x7FFF, name, sizeof(name)) == 10 && strcmp(name, "_func_7FFF") == 0);
    CHECK(cinnabar_names(context, CINNABAR_FUNCTION, each, &seen) > 500 && seen.names == 10);

    seen.context = context;
    CHECK(cinnabar_compile(context, source, sizeof(source) - 1, "t.gsc", CINNABAR_NUL, NULL, &script, &fault) == CINNABAR_MISTAKE);
    CHECK(script == NULL && cinnabar_fault_line(fault) == 1 && cinnabar_fault_col(fault) == 1);
    cinnabar_fault_free(fault);
    options.include = include;
    options.user = &seen;
    CHECK(cinnabar_compile(context, source, CINNABAR_NUL, "t.gsc", CINNABAR_NUL, &options, &script, &fault) == CINNABAR_OK);
    CHECK(script != NULL && fault == NULL && seen.asked == 1);
    CHECK(cinnabar_check(context, source, CINNABAR_NUL, "t.gsc", CINNABAR_NUL, &options, NULL) == CINNABAR_OK);
    CHECK(cinnabar_check(context, NULL, CINNABAR_NUL, "t.gsc", CINNABAR_NUL, &options, &fault) == CINNABAR_MISUSE);
    CHECK(strcmp(cinnabar_fault_said(fault, NULL), "a null where text belongs") == 0);
    cinnabar_fault_free(fault);
    options.reserved = 1;
    CHECK(cinnabar_check(context, source, CINNABAR_NUL, "t.gsc", CINNABAR_NUL, &options, NULL) == CINNABAR_MISUSE);
    options.reserved = 0;
    options.size = 0;
    CHECK(cinnabar_check(context, source, CINNABAR_NUL, "t.gsc", CINNABAR_NUL, &options, NULL) == CINNABAR_MISUSE);

    CHECK(cinnabar_decompile(context, script, &text, &fault) == CINNABAR_OK);
    CHECK(strstr(cinnabar_buffer_data(text, &size), "mymod_print( maps\\lib::helper( 1 ) )") != NULL);
    CHECK(size == strlen(cinnabar_buffer_data(text, NULL)));
    cinnabar_buffer_free(text);
    CHECK(cinnabar_disassemble(context, script, &text, NULL) == CINNABAR_OK);
    CHECK(strstr(cinnabar_buffer_data(text, NULL), "mymod_heal") != NULL);
    cinnabar_buffer_free(text);

    CHECK(cinnabar_assembly_new(context, script, &assembly, NULL) == CINNABAR_OK);
    CHECK(strcmp(cinnabar_assembly_routines(assembly, &count)[0].name.data, "main") == 0 && count == 1);
    instructions = cinnabar_assembly_instructions(assembly, &count);
    for (at = 0; at < count; at++)
    {
        CHECK(cinnabar_assembly_at(assembly, instructions[at].offset) == &instructions[at]);
        CHECK(instructions[at].line <= 7 && (at == 0 || instructions[at].line >= 3));
    }
    CHECK(count > 5 && cinnabar_assembly_at(assembly, 0xFFFFFF) == NULL);
    cinnabar_assembly_free(assembly);

    CHECK(cinnabar_script_file(context, script, &text, NULL) == CINNABAR_OK);
    bytecode = (const uint8_t *)cinnabar_buffer_data(text, &size);
    CHECK(cinnabar_script_open(bytecode, size, &copy, NULL) == CINNABAR_OK);
    cinnabar_buffer_free(text);
    bytecode = cinnabar_script_data(copy, CINNABAR_BYTECODE, &count);
    CHECK(memcmp(bytecode, cinnabar_script_data(script, CINNABAR_BYTECODE, &size), count) == 0 && size == count);
    CHECK(cinnabar_script_data(copy, 9, &size) == NULL && size == 0);
    cinnabar_script_free(copy);
    CHECK(cinnabar_script_open("junk", 4, &copy, &fault) == CINNABAR_UNREADABLE && copy == NULL);
    cinnabar_fault_free(fault);

    CHECK(count_given == 2);
    includes(context, script);
    cinnabar_script_free(script);
    defines();
    lists();
    files(given[1]);

    CHECK(cinnabar_remove(context, CINNABAR_FUNCTION, "mymod_print", CINNABAR_NUL, &found) == CINNABAR_OK && found == print);
    CHECK(cinnabar_compile(context, source, CINNABAR_NUL, "t.gsc", CINNABAR_NUL, NULL, &script, NULL) != CINNABAR_OK && script == NULL);

    cinnabar_context_free(context);
    cinnabar_context_free(NULL);
    cinnabar_script_free(NULL);
    cinnabar_buffer_free(NULL);
    cinnabar_fault_free(NULL);
    puts("c: ok");
    return 0;
}

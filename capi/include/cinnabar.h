/* cinnabar as a c library: docs/c.md, gpl-3.0 */

#pragma once

/* written by cbindgen from capi/src, not by hand: docs/c.md#the-header */

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifndef CINNABAR_API
#define CINNABAR_API
#endif

#define CINNABAR_NUL ((size_t)-1)

#define CINNABAR_ABI 1

#define CINNABAR_ANY UINT64_MAX

#define CINNABAR_DEV 0

#define CINNABAR_PROD 1

#define CINNABAR_DEVMAP_USUAL 0

#define CINNABAR_DEVMAP_WITH 1

#define CINNABAR_DEVMAP_WITHOUT 2

#define CINNABAR_LENIENT 1

#define CINNABAR_CLIENT 2

#define CINNABAR_BYTECODE 0

#define CINNABAR_STACK 1

#define CINNABAR_DEVMAP 2

typedef struct cinnabar_assembly cinnabar_assembly;

typedef struct cinnabar_buffer cinnabar_buffer;

typedef struct cinnabar_context cinnabar_context;

typedef struct cinnabar_fault cinnabar_fault;

typedef struct cinnabar_included cinnabar_included;

typedef struct cinnabar_script cinnabar_script;

typedef struct cinnabar_zone cinnabar_zone;

typedef uint32_t cinnabar_game;

typedef uint32_t cinnabar_kind;

typedef uint32_t cinnabar_status;

typedef struct cinnabar_view
{
    const char *data;
    size_t size;
} cinnabar_view;

typedef struct cinnabar_routine
{
    struct cinnabar_view name;
    uint32_t offset;
    uint32_t size;
    size_t first;
    size_t count;
} cinnabar_routine;

typedef struct cinnabar_instruction
{
    struct cinnabar_view name;
    const struct cinnabar_view *operands;
    size_t operand_count;
    uint32_t offset;
    uint32_t size;
    uint32_t line;
    uint32_t col;
    uint32_t opcode;
    uint32_t routine;
} cinnabar_instruction;

typedef bool (*cinnabar_name_fn)(void *user, const char *name, size_t size, uint64_t id);

typedef struct cinnabar_define
{
    const char *name;
    const char *text;
} cinnabar_define;

typedef void (*cinnabar_include_fn)(void *user, const char *name, size_t size, struct cinnabar_included *file);

typedef struct cinnabar_options
{
    size_t size;
    uint32_t build;
    uint32_t devmap;
    uint32_t flags;
    uint32_t reserved;
    const struct cinnabar_define *defines;
    size_t define_count;
    cinnabar_include_fn include;
    void *user;
} cinnabar_options;

typedef struct cinnabar_entry
{
    struct cinnabar_view name;
    const uint8_t *data;
    size_t size;
} cinnabar_entry;

#define CINNABAR_OK 0

#define CINNABAR_MISTAKE 1

#define CINNABAR_UNREADABLE 2

#define CINNABAR_UNKNOWN 3

#define CINNABAR_TAKEN 4

#define CINNABAR_UNFIT 5

#define CINNABAR_RANGE 6

#define CINNABAR_HASHED 7

#define CINNABAR_FIXED 8

#define CINNABAR_FULL 9

#define CINNABAR_MISUSE 10

#define CINNABAR_INTERNAL 11

#define CINNABAR_IW5 1

#define CINNABAR_IW6 2

#define CINNABAR_IW7 3

#define CINNABAR_IW8 4

#define CINNABAR_IW9 5

#define CINNABAR_S1 6

#define CINNABAR_S2 7

#define CINNABAR_S4 8

#define CINNABAR_H1 9

#define CINNABAR_H2 10

#define CINNABAR_JUP 11

#define CINNABAR_BO6 12

#define CINNABAR_BO6_V1 13

#define CINNABAR_BO7 14

#define CINNABAR_IW8_120 15

#define CINNABAR_JUP_SP 16

#define CINNABAR_MW4 17

#define CINNABAR_MW4_1B 18

#define CINNABAR_MW4_1A 19

#define CINNABAR_T9 20

#define CINNABAR_FUNCTION 1

#define CINNABAR_METHOD 2

#define CINNABAR_TOKEN 3

#define CINNABAR_PATH 4

#define CINNABAR_OPCODE 5

#define CINNABAR_HASH 6

#define CINNABAR_DVAR 7

#define CINNABAR_ASSET 8

#define CINNABAR_TAG 9

#define CINNABAR_SCRIPT 10

#define CINNABAR_OMNVAR 11

#define CINNABAR_TEXT 12

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

CINNABAR_API uint32_t cinnabar_abi(void);

CINNABAR_API const char *cinnabar_version(void);

CINNABAR_API const char *cinnabar_game_name(cinnabar_game game);

CINNABAR_API cinnabar_game cinnabar_game_from_name(const char *name, size_t size);

CINNABAR_API const char *cinnabar_kind_name(cinnabar_kind kind);

CINNABAR_API cinnabar_kind cinnabar_kind_from_name(const char *name, size_t size);

CINNABAR_API const char *cinnabar_buffer_data(const struct cinnabar_buffer *buffer, size_t *size);

CINNABAR_API void cinnabar_buffer_free(struct cinnabar_buffer *buffer);

CINNABAR_API const char *cinnabar_fault_said(const struct cinnabar_fault *fault, size_t *size);

CINNABAR_API cinnabar_status cinnabar_fault_status(const struct cinnabar_fault *fault);

CINNABAR_API uint32_t cinnabar_fault_line(const struct cinnabar_fault *fault);

CINNABAR_API uint32_t cinnabar_fault_col(const struct cinnabar_fault *fault);

CINNABAR_API void cinnabar_fault_free(struct cinnabar_fault *fault);

CINNABAR_API
cinnabar_status cinnabar_assembly_new(const struct cinnabar_context *context,
                                      const struct cinnabar_script *script,
                                      struct cinnabar_assembly **assembly,
                                      struct cinnabar_fault **fault);

CINNABAR_API void cinnabar_assembly_free(struct cinnabar_assembly *assembly);

CINNABAR_API const struct cinnabar_routine *cinnabar_assembly_routines(const struct cinnabar_assembly *assembly, size_t *count);

CINNABAR_API const struct cinnabar_instruction *cinnabar_assembly_instructions(const struct cinnabar_assembly *assembly, size_t *count);

CINNABAR_API const struct cinnabar_instruction *cinnabar_assembly_at(const struct cinnabar_assembly *assembly, uint32_t offset);

CINNABAR_API struct cinnabar_context *cinnabar_context_new(cinnabar_game game);

CINNABAR_API struct cinnabar_context *cinnabar_context_copy(const struct cinnabar_context *context);

CINNABAR_API void cinnabar_context_free(struct cinnabar_context *context);

CINNABAR_API cinnabar_game cinnabar_context_game(const struct cinnabar_context *context);

CINNABAR_API
cinnabar_status cinnabar_add(struct cinnabar_context *context,
                             cinnabar_kind kind,
                             const char *name,
                             size_t size,
                             uint64_t id,
                             uint64_t *given,
                             struct cinnabar_fault **fault);

CINNABAR_API
cinnabar_status cinnabar_remove(struct cinnabar_context *context,
                                cinnabar_kind kind,
                                const char *name,
                                size_t size,
                                uint64_t *id);

CINNABAR_API size_t cinnabar_learn(struct cinnabar_context *context, const char *names, size_t size);

CINNABAR_API void cinnabar_share(struct cinnabar_context *context, const struct cinnabar_context *from);

CINNABAR_API
cinnabar_status cinnabar_id(const struct cinnabar_context *context,
                            cinnabar_kind kind,
                            const char *name,
                            size_t size,
                            uint64_t *id);

CINNABAR_API size_t cinnabar_name(const struct cinnabar_context *context, cinnabar_kind kind, uint64_t id, char *to, size_t size);

CINNABAR_API size_t cinnabar_shown(const struct cinnabar_context *context, cinnabar_kind kind, uint64_t id, char *to, size_t size);

CINNABAR_API size_t cinnabar_names(const struct cinnabar_context *context, cinnabar_kind kind, cinnabar_name_fn each, void *user);

CINNABAR_API
cinnabar_status cinnabar_compile(const struct cinnabar_context *context,
                                 const char *source,
                                 size_t source_size,
                                 const char *name,
                                 size_t name_size,
                                 const struct cinnabar_options *options,
                                 struct cinnabar_script **script,
                                 struct cinnabar_fault **fault);

CINNABAR_API
cinnabar_status cinnabar_check(const struct cinnabar_context *context,
                               const char *source,
                               size_t source_size,
                               const char *name,
                               size_t name_size,
                               const struct cinnabar_options *options,
                               struct cinnabar_fault **fault);

CINNABAR_API
cinnabar_status cinnabar_functions(const struct cinnabar_context *context,
                                   const char *source,
                                   size_t source_size,
                                   const char *name,
                                   size_t name_size,
                                   const struct cinnabar_options *options,
                                   struct cinnabar_buffer **names,
                                   struct cinnabar_fault **fault);

CINNABAR_API void cinnabar_include_source(struct cinnabar_included *file, const char *source, size_t size);

CINNABAR_API
void cinnabar_include_compiled(struct cinnabar_included *file,
                               const void *bytecode,
                               size_t bytecode_size,
                               const void *stack,
                               size_t stack_size);

CINNABAR_API void cinnabar_include_script(struct cinnabar_included *file, const struct cinnabar_script *script);

CINNABAR_API void cinnabar_include_functions(struct cinnabar_included *file, const char *names, size_t size);

CINNABAR_API void cinnabar_include_refuse(struct cinnabar_included *file, const char *said, size_t size);

CINNABAR_API
cinnabar_status cinnabar_script_new(const void *bytecode,
                                    size_t bytecode_size,
                                    const void *stack,
                                    size_t stack_size,
                                    const void *devmap,
                                    size_t devmap_size,
                                    struct cinnabar_script **script,
                                    struct cinnabar_fault **fault);

CINNABAR_API
cinnabar_status cinnabar_script_open(const void *file,
                                     size_t size,
                                     struct cinnabar_script **script,
                                     struct cinnabar_fault **fault);

CINNABAR_API void cinnabar_script_free(struct cinnabar_script *script);

CINNABAR_API const uint8_t *cinnabar_script_data(const struct cinnabar_script *script, uint32_t part, size_t *size);

CINNABAR_API
cinnabar_status cinnabar_script_file(const struct cinnabar_context *context,
                                     const struct cinnabar_script *script,
                                     struct cinnabar_buffer **file,
                                     struct cinnabar_fault **fault);

CINNABAR_API
cinnabar_status cinnabar_decompile(const struct cinnabar_context *context,
                                   const struct cinnabar_script *script,
                                   struct cinnabar_buffer **source,
                                   struct cinnabar_fault **fault);

CINNABAR_API
cinnabar_status cinnabar_disassemble(const struct cinnabar_context *context,
                                     const struct cinnabar_script *script,
                                     struct cinnabar_buffer **listing,
                                     struct cinnabar_fault **fault);

CINNABAR_API
cinnabar_status cinnabar_object_decompile(const struct cinnabar_context *names,
                                          const void *file,
                                          size_t file_size,
                                          const void *debug,
                                          size_t debug_size,
                                          struct cinnabar_buffer **source,
                                          struct cinnabar_fault **fault);

CINNABAR_API
cinnabar_status cinnabar_object_disassemble(const struct cinnabar_context *names,
                                            const void *file,
                                            size_t file_size,
                                            const void *debug,
                                            size_t debug_size,
                                            struct cinnabar_buffer **listing,
                                            struct cinnabar_fault **fault);

CINNABAR_API cinnabar_status cinnabar_zone_open(const void *file, size_t size, struct cinnabar_zone **zone, struct cinnabar_fault **fault);

CINNABAR_API void cinnabar_zone_free(struct cinnabar_zone *zone);

CINNABAR_API cinnabar_game cinnabar_zone_game(const struct cinnabar_zone *zone);

CINNABAR_API const struct cinnabar_entry *cinnabar_zone_scripts(const struct cinnabar_zone *zone, size_t *count);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus

// the preprocessor: defines swapped into code and strings, #ifdef and #ifndef, #else,
// and a define longer than its name, which acts swaps through to the end of the file
#define SHORT_NAME 1
#define EMPTY_DEFINE
#ifndef _GSC
#error not a server script
#endif
#ifdef UNDEFINED_THING
#define NEVER 1
#else
#define WHEN_UNDEFINED 2
#endif

#namespace custom_prepro;

values()
{
    a = SHORT_NAME;
    b = WHEN_UNDEFINED EMPTY_DEFINE;
    level.custom_text = "SHORT_NAME is swapped in strings too";
    return a + b;
}

#define X 100

late()
{
    return X + X;
}

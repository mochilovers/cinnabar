#ifdef _WIN32
extern "C" __declspec(dllimport) int example_run();
#else
extern "C" int example_run();
#endif

int main()
{
    return example_run();
}

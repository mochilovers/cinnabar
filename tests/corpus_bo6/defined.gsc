#namespace defined;

function init()
{
#ifdef BO6
    level._client = "bo6";
#else
    level._client = "jup";
#endif
#ifdef SCALE
    return SCALE * 2;
#else
    return 0;
#endif
}

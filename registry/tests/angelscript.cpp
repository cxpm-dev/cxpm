// angelscript: create and release a script engine.
#include <angelscript.h>
#include <iostream>
int main() {
    asIScriptEngine* engine = asCreateScriptEngine();
    if (!engine) return 1;
    std::cout << "angelscript " << asGetLibraryVersion() << '\n';
    engine->ShutDownAndRelease();
}

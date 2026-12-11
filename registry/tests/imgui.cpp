#include <imgui.h>
#include <iostream>
int main() {
    IMGUI_CHECKVERSION();
    ImGui::CreateContext();
    ImGuiIO& io = ImGui::GetIO();
    io.DisplaySize = ImVec2(320, 240);
    io.DeltaTime = 1.0f / 60.0f;
    unsigned char* pixels = nullptr;
    int width = 0, height = 0;
    io.Fonts->GetTexDataAsRGBA32(&pixels, &width, &height);
    ImGui::NewFrame();
    ImGui::Begin("cxpm");
    ImGui::Text("hello");
    ImGui::End();
    ImGui::Render();
    std::cout << "imgui " << IMGUI_VERSION << ' ' << (ImGui::GetDrawData()->CmdListsCount > 0) << '\n';
    ImGui::DestroyContext();
}

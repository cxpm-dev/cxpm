#include <curl/curl.h>
#include <iostream>
// A real HTTPS request: checks TLS and the system's certificates.
int main() {
    curl_global_init(CURL_GLOBAL_DEFAULT);
    long status = 0;
    for (int attempt = 0; attempt < 3 && status != 200; ++attempt) {
        CURL* curl = curl_easy_init();
        char error[CURL_ERROR_SIZE] = "";
        curl_easy_setopt(curl, CURLOPT_URL, "https://example.com/");
        curl_easy_setopt(curl, CURLOPT_NOBODY, 1L);
        curl_easy_setopt(curl, CURLOPT_TIMEOUT, 20L);
        curl_easy_setopt(curl, CURLOPT_ERRORBUFFER, error);
        CURLcode res = curl_easy_perform(curl);
        if (res == CURLE_OK) {
            curl_easy_getinfo(curl, CURLINFO_RESPONSE_CODE, &status);
        } else {
            char* ca = nullptr;
            curl_easy_getinfo(curl, CURLINFO_CAINFO, &ca);
            std::cerr << "attempt " << attempt + 1 << ": " << curl_easy_strerror(res) << ": " << error
                      << " (CA bundle: " << (ca ? ca : "none") << ")\n";
        }
        curl_easy_cleanup(curl);
    }
    curl_global_cleanup();
    std::cout << "curl " << curl_version_info(CURLVERSION_NOW)->version << ' ' << status << '\n';
    return status == 200 ? 0 : 1;
}

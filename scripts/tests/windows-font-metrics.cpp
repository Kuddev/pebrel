// Compare the exact DirectWrite registration/layout path across Windows runtimes.
#include <windows.h>
#include <dwrite_3.h>
#include <wrl/client.h>
#include <cstdio>
#include <fstream>
#include <vector>
#include <string>
#include <stdexcept>
using Microsoft::WRL::ComPtr;
static void check(HRESULT hr) { if (FAILED(hr)) { std::fprintf(stderr,"HRESULT %08lx\n",hr); throw std::runtime_error("DirectWrite failed"); } }
struct Renderer final : IDWriteTextRenderer {
    ULONG refs=1;
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID iid,void** p) override {
        if(iid==__uuidof(IUnknown)||iid==__uuidof(IDWriteTextRenderer)||iid==__uuidof(IDWritePixelSnapping)){*p=this; AddRef(); return S_OK;} *p=nullptr; return E_NOINTERFACE;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return ++refs; }
    ULONG STDMETHODCALLTYPE Release() override { auto n=--refs; if(!n) delete this; return n; }
    HRESULT STDMETHODCALLTYPE IsPixelSnappingDisabled(void*,BOOL* p) override {*p=FALSE;return S_OK;}
    HRESULT STDMETHODCALLTYPE GetCurrentTransform(void*,DWRITE_MATRIX* p) override {*p={1,0,0,1,0,0};return S_OK;}
    HRESULT STDMETHODCALLTYPE GetPixelsPerDip(void*,FLOAT* p) override {*p=1;return S_OK;}
    HRESULT STDMETHODCALLTYPE DrawGlyphRun(void* context,FLOAT x,FLOAT y,DWRITE_MEASURING_MODE,const DWRITE_GLYPH_RUN* run,const DWRITE_GLYPH_RUN_DESCRIPTION*,IUnknown*) override {
        auto factory=static_cast<IDWriteFactory5*>(context);
        DWRITE_FONT_METRICS metrics{}; run->fontFace->GetMetrics(&metrics);
        ComPtr<IDWriteGlyphRunAnalysis> analysis;
        auto hr=factory->CreateGlyphRunAnalysis(run,nullptr,DWRITE_RENDERING_MODE1_NATURAL_SYMMETRIC,DWRITE_MEASURING_MODE_NATURAL,DWRITE_GRID_FIT_MODE_DISABLED,DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE,0,0,&analysis);
        RECT bounds{}; if(SUCCEEDED(hr)) hr=analysis->GetAlphaTextureBounds(DWRITE_TEXTURE_ALIASED_1x1,&bounds);
        std::printf("  run x=%.3f y=%.3f em=%.3f glyphs=%u face_ascent=%u face_descent=%u upem=%u raster_top=%ld raster_bottom=%ld hr=%08lx\n",x,y,run->fontEmSize,run->glyphCount,metrics.ascent,metrics.descent,metrics.designUnitsPerEm,bounds.top,bounds.bottom,hr);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE DrawUnderline(void*,FLOAT,FLOAT,const DWRITE_UNDERLINE*,IUnknown*) override{return S_OK;}
    HRESULT STDMETHODCALLTYPE DrawStrikethrough(void*,FLOAT,FLOAT,const DWRITE_STRIKETHROUGH*,IUnknown*) override{return S_OK;}
    HRESULT STDMETHODCALLTYPE DrawInlineObject(void*,FLOAT,FLOAT,IDWriteInlineObject*,BOOL,BOOL,IUnknown*) override{return S_OK;}
};
int wmain(int argc,wchar_t** argv) {
 try {
    if(argc!=3) return 2;
    HMODULE dll=LoadLibraryExW(argv[1],nullptr,LOAD_WITH_ALTERED_SEARCH_PATH);
    if(!dll){std::printf("LoadLibrary error=%lu\n",GetLastError());return 3;}
    using Create=HRESULT(WINAPI*)(DWRITE_FACTORY_TYPE,REFIID,IUnknown**);
    auto create=reinterpret_cast<Create>(GetProcAddress(dll,"DWriteCreateFactory"));
    if(!create) return 4;
    ComPtr<IDWriteFactory5> factory;
    check(create(DWRITE_FACTORY_TYPE_ISOLATED,__uuidof(IDWriteFactory5),reinterpret_cast<IUnknown**>(factory.GetAddressOf())));
    ComPtr<IDWriteInMemoryFontFileLoader> loader; check(factory->CreateInMemoryFontFileLoader(&loader));
    check(factory->RegisterFontFileLoader(loader.Get()));
    std::ifstream input(argv[2],std::ios::binary);
    if(!input) return 5;
    std::vector<char> bytes((std::istreambuf_iterator<char>(input)),{});
    ComPtr<IDWriteFontFile> file;
    check(loader->CreateInMemoryFontFileReference(factory.Get(),bytes.data(),static_cast<UINT32>(bytes.size()),nullptr,&file));
    ComPtr<IDWriteFontSetBuilder1> builder; check(factory->CreateFontSetBuilder(&builder)); check(builder->AddFontFile(file.Get()));
    ComPtr<IDWriteFontSet> set; check(builder->CreateFontSet(&set));
    ComPtr<IDWriteFontCollection1> collection; check(factory->CreateFontCollectionFromFontSet(set.Get(),&collection));
    std::printf("families=%u faces=%u bytes=%zu\n",collection->GetFontFamilyCount(),set->GetFontCount(),bytes.size());
    ComPtr<Renderer> renderer; renderer.Attach(new Renderer);
    float font_size=14;
    if(auto value=_wgetenv(L"FONT_PROBE_SIZE")) font_size=static_cast<float>(_wtof(value));
    for(auto family:{L"Geist",L"Segoe UI"}) for(int weight:{100,200,300,400,500,600,700,800,900}) for(auto text:{L"Pebrel",L"Agents",L"GitHub \u4ed3\u5e93",L"\u8bbe\u7f6e"}) {
        bool system=wcscmp(family,L"Geist")!=0;
        ComPtr<IDWriteFontCollection1> current=collection;
        if(system) check(factory->GetSystemFontCollection(FALSE,&current,TRUE));
        ComPtr<IDWriteFontSet> fonts; check(current->GetFontSet(&fonts));
        ComPtr<IDWriteFontSet> matches; check(fonts->GetMatchingFonts(family,static_cast<DWRITE_FONT_WEIGHT>(weight),DWRITE_FONT_STRETCH_NORMAL,DWRITE_FONT_STYLE_NORMAL,&matches));
        if(!matches->GetFontCount()) { std::printf("no match for weight=%d\n",weight);continue; }
        ComPtr<IDWriteFontFaceReference> reference; check(matches->GetFontFaceReference(0,&reference));
        ComPtr<IDWriteFontFace3> face; check(reference->CreateFontFace(&face));
        DWRITE_FONT_METRICS1 m{}; face->GetMetrics(&m);
        std::printf("family=%ls weight=%d actual=%d text=",family,weight,face->GetWeight());
        for(auto p=text;*p;++p) std::printf("%04x",*p);
        std::printf(" face asc=%u desc=%u gap=%d upem=%u\n",m.ascent,m.descent,m.lineGap,m.designUnitsPerEm);
        ComPtr<IDWriteTextFormat> format;
        check(factory->CreateTextFormat(family,current.Get(),face->GetWeight(),face->GetStyle(),DWRITE_FONT_STRETCH_NORMAL,font_size,L"zh-CN",&format));
        ComPtr<IDWriteTextLayout> layout;
        check(factory->CreateTextLayout(text,static_cast<UINT32>(wcslen(text)),format.Get(),10000,10000,&layout));
        DWRITE_LINE_METRICS lines[4]{};UINT32 count=0;check(layout->GetLineMetrics(lines,4,&count));
        float baseline=(20-lines[0].height)/2+lines[0].baseline;
        std::printf(" layout height=%.3f baseline=%.3f centered=%.3f lines=%u\n",lines[0].height,lines[0].baseline,baseline,count);
        check(layout->Draw(factory.Get(),renderer.Get(),0,0));
    }
    check(factory->UnregisterFontFileLoader(loader.Get()));
    return 0;
 } catch(const std::exception& e) {std::fprintf(stderr,"%s\n",e.what());return 1;}
}

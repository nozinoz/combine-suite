// c11 bench: Mixxx's kaitai .ksy walk (lib/rekordbox-metadata + the table walk of rekordboxfeature.cpp
// parseDeviceDB / readAnalyze), as a command line dumper and a timer. No Qt: strings are decoded here.
// Usage: mx_dump pdb FILE [N]   |   mx_dump anlz FILE [N]      (N > 0: parse N times, print the time only)
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <iostream>
#include <map>
#include <string>

#include "kaitai/kaitaistream.h"
#include "rekordbox_anlz.h"
#include "rekordbox_pdb.h"

template <class T, class B>
static bool instanceof_(B* p) {
    return dynamic_cast<T*>(p) != nullptr;
}

static std::string utf8_of_utf16(const std::string& s, bool be) {
    std::string out;
    for (size_t i = 0; i + 1 < s.size(); i += 2) {
        unsigned a = (unsigned char)s[i], b = (unsigned char)s[i + 1];
        unsigned c = be ? (a << 8 | b) : (b << 8 | a);
        if (c >= 0xD800 && c < 0xDC00 && i + 3 < s.size()) {
            unsigned a2 = (unsigned char)s[i + 2], b2 = (unsigned char)s[i + 3];
            unsigned d = be ? (a2 << 8 | b2) : (b2 << 8 | a2);
            c = 0x10000 + ((c - 0xD800) << 10) + (d - 0xDC00);
            i += 2;
        }
        if (c == 0) continue; // Mixxx removes NULs
        if (c < 0x80) out += (char)c;
        else if (c < 0x800) { out += (char)(0xC0 | c >> 6); out += (char)(0x80 | (c & 0x3F)); }
        else if (c < 0x10000) { out += (char)(0xE0 | c >> 12); out += (char)(0x80 | ((c >> 6) & 0x3F)); out += (char)(0x80 | (c & 0x3F)); }
        else { out += (char)(0xF0 | c >> 18); out += (char)(0x80 | ((c >> 12) & 0x3F)); out += (char)(0x80 | ((c >> 6) & 0x3F)); out += (char)(0x80 | (c & 0x3F)); }
    }
    return out;
}

// as getText in rekordboxfeature.cpp: three string kinds are handled, others give an empty text
static std::string getText(rekordbox_pdb_t::device_sql_string_t* s) {
    std::string text;
    auto* b = s->body();
    if (instanceof_<rekordbox_pdb_t::device_sql_short_ascii_t>(b)) text = static_cast<rekordbox_pdb_t::device_sql_short_ascii_t*>(b)->text();
    else if (instanceof_<rekordbox_pdb_t::device_sql_long_ascii_t>(b)) text = static_cast<rekordbox_pdb_t::device_sql_long_ascii_t*>(b)->text();
    else if (instanceof_<rekordbox_pdb_t::device_sql_long_utf16le_t>(b)) text = utf8_of_utf16(static_cast<rekordbox_pdb_t::device_sql_long_utf16le_t*>(b)->text(), false);
    std::string o;
    for (char c : text) {
        if (!c) continue;
        if (c == '\\') o += "\\\\";
        else if (c == '\n') o += "\\n";
        else if (c == '\t') o += "\\t";
        else if (c == '\r') o += "\\r";
        else o += c;
    }
    return o;
}

static int dump_pdb(const char* path, bool print) {
    std::ifstream ifs(path, std::ifstream::binary);
    kaitai::kstream ks(&ifs);
    rekordbox_pdb_t db(&ks);
    using PT = rekordbox_pdb_t;
    PT::page_type_t order[8] = {PT::PAGE_TYPE_KEYS, PT::PAGE_TYPE_GENRES, PT::PAGE_TYPE_ARTISTS, PT::PAGE_TYPE_ALBUMS,
                                PT::PAGE_TYPE_PLAYLIST_ENTRIES, PT::PAGE_TYPE_TRACKS, PT::PAGE_TYPE_PLAYLIST_TREE, PT::PAGE_TYPE_HISTORY};
    long rows = 0;
    for (int oi = 0; oi < 8; oi++) {
        for (const auto& table : *db.tables()) {
            if (table->type() != order[oi]) continue;
            uint16_t lastIndex = table->last_page()->index();
            PT::page_ref_t* cur = table->first_page();
            while (true) {
                PT::page_t* page = cur->body();
                if (page->is_data_page()) {
                    for (const auto& rg : *page->row_groups()) {
                        for (const auto& rr : *rg->rows()) {
                            if (!rr->present()) continue;
                            rows++;
                            if (!print) {
                                // touch the strings like Mixxx does
                                if (order[oi] == PT::PAGE_TYPE_TRACKS) { auto* t = static_cast<PT::track_row_t*>(rr->body()); getText(t->title()); getText(t->file_path()); getText(t->comment()); getText(t->analyze_path()); }
                                continue;
                            }
                            switch (order[oi]) {
                            case PT::PAGE_TYPE_KEYS: { auto* k = static_cast<PT::key_row_t*>(rr->body()); printf("KEY\t%u\t%s\n", k->id(), getText(k->name()).c_str()); } break;
                            case PT::PAGE_TYPE_GENRES: { auto* k = static_cast<PT::genre_row_t*>(rr->body()); printf("GENRE\t%u\t%s\n", k->id(), getText(k->name()).c_str()); } break;
                            case PT::PAGE_TYPE_ARTISTS: { auto* k = static_cast<PT::artist_row_t*>(rr->body()); printf("ARTIST\t%u\t%s\n", k->id(), getText(k->name()).c_str()); } break;
                            case PT::PAGE_TYPE_ALBUMS: { auto* k = static_cast<PT::album_row_t*>(rr->body()); printf("ALBUM\t%u\t%s\n", k->id(), getText(k->name()).c_str()); } break;
                            case PT::PAGE_TYPE_PLAYLIST_ENTRIES: { auto* e = static_cast<PT::playlist_entry_row_t*>(rr->body()); printf("PLENTRY\t%u\t%u\t%u\n", e->playlist_id(), e->entry_index(), e->track_id()); } break;
                            case PT::PAGE_TYPE_TRACKS: {
                                auto* t = static_cast<PT::track_row_t*>(rr->body());
                                printf("TRACK\t%u\t%s\tartist=%u\talbum=%u\tgenre=%u\tkey=%u\ttempo=%u\tduration=%u\trating=%u\tbitrate=%u\tcomment=%s\tpath=%s\tanlz=%s\n", t->id(),
                                       getText(t->title()).c_str(), t->artist_id(), t->album_id(), t->genre_id(), t->key_id(), t->tempo(), t->duration(), t->rating(), t->bitrate(),
                                       getText(t->comment()).c_str(), getText(t->file_path()).c_str(), getText(t->analyze_path()).c_str());
                            } break;
                            case PT::PAGE_TYPE_PLAYLIST_TREE: { auto* p = static_cast<PT::playlist_tree_row_t*>(rr->body()); printf("PLTREE\t%u\tparent=%u\tsort=%u\tfolder=%d\t%s\n", p->id(), p->parent_id(), p->sort_order(), (int)p->is_folder(), getText(p->name()).c_str()); } break;
                            default: break;
                            }
                        }
                    }
                }
                if (cur->index() == lastIndex) break;
                cur = page->next_page(); // as Mixxx: no cycle check
            }
        }
    }
    return rows > 0 ? 0 : 0;
}

static int dump_anlz(const char* path, bool print) {
    std::ifstream ifs(path, std::ifstream::binary);
    kaitai::kstream ks(&ifs);
    rekordbox_anlz_t anlz(&ks);
    for (const auto& section : *anlz.sections()) {
        switch (section->fourcc()) {
        case rekordbox_anlz_t::SECTION_TAGS_BEAT_GRID: {
            auto* g = static_cast<rekordbox_anlz_t::beat_grid_tag_t*>(section->body());
            for (const auto& b : *g->beats()) if (print) printf("BEAT\t%u\t%u\t%u\n", b->beat_number(), b->tempo(), b->time());
        } break;
        case rekordbox_anlz_t::SECTION_TAGS_CUES: {
            auto* c = static_cast<rekordbox_anlz_t::cue_tag_t*>(section->body());
            for (const auto& e : *c->cues()) if (print) printf("CUE\tlist=%d\ttype=%d\thot=%u\ttime=%u\tloop=%u\n", (int)c->type(), (int)e->type(), e->hot_cue(), e->time(), e->loop_time());
        } break;
        case rekordbox_anlz_t::SECTION_TAGS_CUES_2: {
            auto* c = static_cast<rekordbox_anlz_t::cue_extended_tag_t*>(section->body());
            for (const auto& e : *c->cues()) if (print) printf("CUE2\tlist=%d\ttype=%d\thot=%u\ttime=%u\tloop=%u\tcolor=%u\n", (int)c->type(), (int)e->type(), e->hot_cue(), e->time(), e->loop_time(), (unsigned)e->color_id());
        } break;
        case rekordbox_anlz_t::SECTION_TAGS_PATH: {
            auto* p = static_cast<rekordbox_anlz_t::path_tag_t*>(section->body());
            if (print) printf("PATH\t%s\n", utf8_of_utf16(p->path(), true).c_str());
        } break;
        default: break;
        }
    }
    return 0;
}

int main(int argc, char** argv) {
    if (argc < 3) return 1;
    std::string kind = argv[1];
    int n = argc > 3 ? atoi(argv[3]) : 0;
    try {
        if (n > 0) {
            auto t0 = std::chrono::steady_clock::now();
            int ok = 0;
            for (int i = 0; i < n; i++) {
                try { if (kind == "pdb") dump_pdb(argv[2], false); else dump_anlz(argv[2], false); ok++; } catch (...) {}
            }
            double s = std::chrono::duration<double>(std::chrono::steady_clock::now() - t0).count();
            printf("TIME %d runs %d ok %.6f s per run\n", n, ok, s / n);
            return 0;
        }
        return kind == "pdb" ? dump_pdb(argv[2], true) : dump_anlz(argv[2], true);
    } catch (const std::exception& e) {
        printf("ERROR %s\n", e.what());
        return 2;
    } catch (...) {
        printf("ERROR unknown\n");
        return 2;
    }
}

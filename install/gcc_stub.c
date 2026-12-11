/* CDY_BOPOMOFO
 * Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
 * Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)
 *
 * The 32-bit DLL links with llvm-mingw, whose unwinder is libunwind, not libgcc. Rust's
 * i686 start-up object still registers its .eh_frame through libgcc's two functions;
 * libunwind finds .eh_frame by walking the loaded module's sections, so there is nothing
 * to register. build.ps1 puts this in the libgcc.a it hands the linker. */
void __register_frame_info(const void *begin, void *object) { (void)begin; (void)object; }
void *__deregister_frame_info(const void *begin) { (void)begin; return 0; }

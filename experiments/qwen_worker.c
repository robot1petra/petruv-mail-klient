/* Synthetic offline controls. Windows x64, llama.cpp b13880. */
#include <windows.h>
#include <fcntl.h>
#include <io.h>
#include <stdio.h>
#include <string.h>
#include "llama.h"
#include "rules.h"

static void quiet(enum ggml_log_level level, const char *text, void *data) {
    (void)level; (void)text; (void)data;
}

static int decode(struct llama_context *ctx, llama_token *tokens, int count) {
    if (count < 1 || llama_decode(ctx, llama_batch_get_one(tokens,count)) != 0) return 0;
    llama_synchronize(ctx);
    return 1;
}

static int infer(struct llama_context *ctx, const struct llama_vocab *vocab,
                 int prefix, const char *input, int length) {
    llama_token tokens[4096];
    char output[4096];
    ULONGLONG start=GetTickCount64();
    const char *tail="<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n";
    int n=llama_tokenize(vocab,input,length,tokens,3839-prefix,false,false);
    if (n<=0) return 0;
    int m=llama_tokenize(vocab,tail,(int)strlen(tail),tokens+n,3840-prefix-n,false,true);
    if (m<=0 || !decode(ctx,tokens,n+m)) return 0;
    ULONGLONG generated=GetTickCount64();
    struct llama_sampler *chain=llama_sampler_chain_init(llama_sampler_chain_default_params());
    struct llama_sampler *grammar=llama_sampler_init_grammar(vocab,GRAMMAR,"root");
    struct llama_sampler *greedy=llama_sampler_init_greedy();
    if (!chain || !grammar || !greedy) return 0;
    llama_sampler_chain_add(chain,grammar);
    llama_sampler_chain_add(chain,greedy);
    int size=0;
    for (int step=0; step<256; ++step) {
        llama_token id=llama_sampler_sample(chain,ctx,-1);
        if (id<0) return 0;
        if (llama_vocab_is_eog(vocab,id)) break;
        int len=llama_token_to_piece(vocab,id,output+size,(int)sizeof(output)-size,0,false);
        if (len<=0 || len>(int)sizeof(output)-size) return 0;
        size+=len;
        if (output[size-1]=='}') break;
        if (!decode(ctx,&id,1)) return 0;
    }
    llama_sampler_free(chain);
    llama_memory_t memory=llama_get_memory(ctx);
    if (!llama_memory_seq_rm(memory,0,prefix,-1) ||
        llama_memory_seq_pos_max(memory,0)!=prefix-1) return 0;
    if (size<2 || output[size-1]!='}') return 0;
    printf("%llu %llu ",generated-start,GetTickCount64()-generated);
    fwrite(output,1,size,stdout);
    putchar('\n');
    fflush(stdout);
    SecureZeroMemory(tokens,sizeof(tokens));
    return 1;
}

static int confined(void) {
    HANDLE token;
    DWORD size=0,app=0;
    BOOL job=FALSE;
    if (!OpenProcessToken(GetCurrentProcess(),TOKEN_QUERY,&token)) return 0;
    BOOL ok=GetTokenInformation(token,TokenIsAppContainer,&app,sizeof(app),&size);
    CloseHandle(token);
    return ok && app==1 && IsProcessInJob(GetCurrentProcess(),NULL,&job) && job;
}

/* Return 0 after five idle minutes. Never accept partial or oversized frames. */
static int next_length(uint32_t *length) {
    HANDLE in=GetStdHandle(STD_INPUT_HANDLE);
    ULONGLONG start=GetTickCount64();
    DWORD available=0,read=0;
    do {
        if (!PeekNamedPipe(in,NULL,0,NULL,&available,NULL)) return -1;
        if (available>=4) {
            if (!ReadFile(in,length,4,&read,NULL) || read!=4 || *length>3840) return -1;
            return *length?1:0;
        }
        Sleep(100);
    } while (GetTickCount64()-start<300000);
    return available?-1:0;
}

int main(void) {
    if (!confined()) return 9;
    uint32_t length=0;
    if (next_length(&length)!=1) return 13;
    _setmode(_fileno(stdout),_O_BINARY);
    ULONGLONG start=GetTickCount64();
    llama_log_set(quiet,NULL);
    ggml_backend_load_all_from_path(".");
    llama_backend_init();
    struct llama_model_params mp=llama_model_default_params();
    mp.n_gpu_layers=0;
    struct llama_model *model=llama_model_load_from_file("qwen3-1.7b-q4_k_m.gguf",mp);
    if (!model) return 10;
    struct llama_context_params cp=llama_context_default_params();
    cp.n_ctx=4096;
    cp.n_batch=4096;
    cp.n_threads=cp.n_threads_batch=2;
    struct llama_context *ctx=llama_init_from_model(model,cp);
    if (!ctx) return 11;
    ULONGLONG loaded=GetTickCount64();
    const struct llama_vocab *vocab=llama_model_get_vocab(model);
    llama_token tokens[2048];
    int prefix=llama_tokenize(vocab,HEADER,(int)strlen(HEADER),tokens,2048,true,true);
    if (!decode(ctx,tokens,prefix)) return 12;
    printf("%llu %llu\n",loaded-start,GetTickCount64()-loaded);
    fflush(stdout);
    for (int i=0;i<1000;++i) {
        char input[3840];
        DWORD read=0,total=0;
        while (total<length) {
            if (!ReadFile(GetStdHandle(STD_INPUT_HANDLE),input+total,length-total,&read,NULL) || !read)
                return 14;
            total+=read;
        }
        if (!infer(ctx,vocab,prefix,input,(int)length)) return 15;
        SecureZeroMemory(input,sizeof(input));
        int next=next_length(&length);
        if (next<0) return 13;
        if (!next) break;
    }
    llama_free(ctx);
    llama_model_free(model);
    llama_backend_free();
    return 0;
}

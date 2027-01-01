"""Experiment A, offline CPU smoke test. Never reads a mailbox or a message file."""
import argparse
import json
import os
from segments import chunks
import time
os.environ.update(HF_HUB_OFFLINE="1", TOKENIZERS_PARALLELISM="false")
import numpy as np
import onnxruntime as ort
from tokenizers import Tokenizer
from assets import verified

class Encoder:
    def __init__(self, directory, quantized):
        model = verified(directory, "minilm-int8.onnx" if quantized else "minilm.onnx")
        tokenizer = verified(directory, "tokenizer.json")
        start = time.perf_counter()
        self.tokenizer = Tokenizer.from_file(str(tokenizer))
        self.tokenizer.no_padding()
        self.tokenizer.no_truncation()
        self.cls, self.sep = [self.tokenizer.token_to_id(t) for t in ("<s>", "</s>")]
        if None in (self.cls, self.sep):
            raise ValueError("Unexpected tokenizer")
        options = ort.SessionOptions()
        options.intra_op_num_threads = 2
        options.inter_op_num_threads = 1
        options.log_severity_level = 3
        self.session = ort.InferenceSession(str(model), sess_options=options, providers=["CPUExecutionProvider"])
        self.load_ms = round((time.perf_counter()-start)*1000, 2)
        self.names = {i.name for i in self.session.get_inputs()}
        if not {"attention_mask", "input_ids"} <= self.names <= {"attention_mask","input_ids","token_type_ids"}:
            raise ValueError("Unexpected inputs")
        self.bytes = model.stat().st_size + tokenizer.stat().st_size

    def chunks(self, text):
        return chunks(self.tokenizer, self.cls, self.sep, text)

    def encode(self, text):
        outputs = []
        for chunk in self.chunks(text):
            ids = np.asarray([chunk], dtype=np.int64)
            inputs = {"input_ids":ids, "attention_mask":np.ones_like(ids)}
            if "token_type_ids" in self.names:
                inputs["token_type_ids"] = np.zeros_like(ids)
            hidden = self.session.run(None, inputs)[0]
            if hidden.shape != (1, len(chunk), 384):
                raise ValueError("Unexpected output shape")
            vector = hidden[0].mean(axis=0)
            norm = np.linalg.norm(vector)
            if not np.isfinite(norm) or norm < 1e-8:
                raise ValueError("Invalid embedding")
            outputs.append(vector/norm)
        if not outputs:
            raise ValueError("Empty input")
        return np.stack(outputs)

def margins(chunks, references):
    """For each category, compare both classes within the same passage."""
    return {key:float(((chunks @ positive.T).max(axis=1) -
                       (chunks @ negative.T).max(axis=1)).max())
            for key, (positive,negative) in references.items()}

def smoke(directory, quantized):
    encoder = Encoder(directory, quantized)
    ordinary = "Porada týmu je ve středu ve dvě hodiny."
    unusual = "Výukový příklad popisuje podvod při změně účtu."
    refs = {"example": (encoder.encode(unusual),encoder.encode(ordinary))}
    tests = [ordinary, "The team will meet on Wednesday at two.", "Porada tímu je v stredu o druhej.", ordinary*40 + "\n" + unusual]
    elapsed, scores, sizes = [], [], []
    for case in tests:
        chunks=list(encoder.chunks(case))
        assert all(2 < len(c) <= 128 for c in chunks)
        start=time.perf_counter()
        matrix=encoder.encode(case)
        scores.append(round(margins(matrix, refs)["example"],5))
        elapsed.append(round(1000*(time.perf_counter()-start),2))
        sizes.append(len(matrix))
    assert sizes[-1]>1 and scores[0]<0<scores[-1]
    return {"precision":"INT8" if quantized else "FP32","ort":ort.__version__,"provider":"CPU","threads":2,
            "model_and_tokenizer_bytes":encoder.bytes,"load_ms":encoder.load_ms,"chunks":sizes,
            "elapsed_ms":elapsed,"example_margins":scores,"classification_benchmark":False}

if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("directory")
    parser.add_argument("--int8",action="store_true")
    args=parser.parse_args()
    print(json.dumps(smoke(args.directory,args.int8)))

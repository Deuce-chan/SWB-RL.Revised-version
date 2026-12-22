"""Exact-size inference graphs for the V4.1 learner in central rollouts."""
from __future__ import annotations

import torch


class V41Graphs:
    """Keep at most eight captured shapes for one learner, on one CUDA device."""

    def __init__(self, model):
        self.model = model
        self.entries = {}
        self.layout = None

    def refresh(self):
        # Adam updates parameters in place. A replaced tensor needs a new capture.
        layout = (
            torch.get_float32_matmul_precision(),
            tuple((v.data_ptr(), v.shape, v.dtype, v.device)
                  for v in (*self.model.parameters(), *self.model.buffers())),
        )
        if layout != self.layout:
            self.entries.clear()
            self.layout = layout

    @torch.no_grad()
    def step(self, observations, hidden, cards, host_cards):
        model = self.model
        batch = len(observations)
        if model.training or not model.v4_1_observation:
            raise ValueError("V4.1 evaluation model required")
        if observations.shape != (batch, model.input_size):
            raise ValueError("invalid V4.1 observation size")
        if cards.shape != (batch, model.card_slot_count) or cards.shape != host_cards.shape:
            raise ValueError("invalid V4.1 card shape")
        if host_cards.min() < 0 or host_cards.max() > model.card_vocabulary_size:
            raise ValueError("card index is outside the policy vocabulary")
        inputs = observations, hidden, cards
        key = tuple((x.shape, x.dtype, x.device) for x in inputs)
        if batch > 64 or (key not in self.entries and len(self.entries) >= 8):
            return model.forward_step(*inputs)
        if key not in self.entries:
            with torch.cuda.device(observations.device):
                current = torch.cuda.current_stream()
                stream = torch.cuda.Stream()
                static = tuple(x.contiguous().clone() for x in inputs)
                stream.wait_stream(current)
                with torch.cuda.stream(stream):
                    for _ in range(3):
                        model._forward_step_v4_1(*static)
                    graph = torch.cuda.CUDAGraph()
                    with torch.cuda.graph(graph, stream=stream):
                        outputs = model._forward_step_v4_1(*static)
                current.wait_stream(stream)
                graph.replay()
                reference = model.forward_step(*inputs)
                if not all(torch.equal(a, b) for a, b in zip(outputs, reference, strict=True)):
                    raise RuntimeError("CUDA graph changed V4.1 outputs")
                self.entries[key] = graph, static, outputs
                return reference
        graph, static, outputs = self.entries[key]
        for dst, src in zip(static, inputs, strict=True):
            dst.copy_(src)
        graph.replay()
        # A seat's hidden state may survive many replays of this batch size.
        return tuple(v.clone() for v in outputs)

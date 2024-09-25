import os
import openai
from datetime import datetime

# Fetch the OpenAI API key from the environment variable
openai_api_key = os.getenv('OPENAI_API_KEY')

if not openai_api_key:
    raise ValueError("Please set the OPENAI_API_KEY environment variable")

client = openai.Client(api_key=openai_api_key)

# List all models
all_models = client.models.list()

# Get the current date
current_date = datetime.now().strftime("%Y-%m-%d")

# File to write the model IDs to, including the date
output_file = f'models_list/gpt_model_ids_{current_date}.txt'

# Open the file in write mode
with open(output_file, 'w') as f:
    for model in all_models:
        print(model.id)
        model_id = model.id
        if model_id.startswith("gpt") or model_id.startswith("chatgpt"):
            # Write each model ID to a new line in the file
            f.write(f"{model_id}\n")

print(f"Model IDs have been written to {output_file}")
